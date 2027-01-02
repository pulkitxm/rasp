use std::process::Command;

fn fixed(source: &str) -> String {
    fixed_file("a.js", "{}", source)
}

fn fixed_by(rule: &str, name: &str, source: &str) -> String {
    let config = format!(
        r#"{{ "plugins": ["unicorn", "typescript"], "categories": {{ "correctness": "off" }}, "rules": {{ "{rule}": "warn" }} }}"#
    );
    fixed_file(name, &config, source)
}

fn fixed_file(name: &str, config: &str, source: &str) -> String {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join(name);
    std::fs::write(&path, source).unwrap();
    std::fs::write(dir.path().join(".oxlintrc.json"), config).unwrap();
    let output = Command::new(env!("CARGO_BIN_EXE_rasp"))
        .args(["lint", "--fix", name])
        .current_dir(dir.path())
        .output()
        .unwrap();
    let text = String::from_utf8_lossy(&output.stdout);
    assert!(output.status.code() == Some(0), "{text}");
    std::fs::read_to_string(path).unwrap()
}

#[test]
fn a_regex_test_on_a_value_of_unknown_type_stays() {
    let source = "export const a = (event) => /^touch/.test(event.type);
export const b = (id) => /-guid$/.test(id);
export const c = () => /^a/.test(document.title.trim());
";
    assert_eq!(fixed(source), source);
}

#[test]
fn a_regex_test_on_a_string_is_replaced() {
    assert_eq!(
        fixed("export const a = (id) => /^touch/.test(`${id}`);\n"),
        "export const a = (id) => `${id}`.startsWith('touch');\n"
    );
}

#[test]
fn a_copy_of_a_value_of_unknown_type_stays_a_copy() {
    let source = "export const a = (x) => [...x.slice(1)];
export const b = (x) => [...x.map((y) => y)];
export const c = (x) => [...x.concat(1)];
export const d = (x) => [...x.filter(Boolean)];
";
    assert_eq!(fixed(source), source);
    assert_eq!(
        fixed("export const a = (x) => [...Object.keys(x)];\n"),
        "export const a = (x) => Object.keys(x);\n"
    );
}

#[test]
fn a_spread_that_is_removed_keeps_its_place_in_the_expression() {
    assert_eq!(
        fixed("export const a = async (x) => [...await Promise.all(x)].length;\n"),
        "export const a = async (x) => (await Promise.all(x)).length;\n"
    );
    let source = "export const a = (f, x) => f(...[], x);\n";
    assert_eq!(fixed(source), source);
}

#[test]
fn a_spread_object_with_an_accessor_is_not_inlined() {
    let source = "let count = 0;
export const a = { ...{ get now() { return (count += 1); } } };
export const b = (parent) => ({ ...{ __proto__: parent } });
";
    assert_eq!(fixed(source), source);
}

#[test]
fn an_await_of_a_plain_value_still_waits() {
    let source = "export async function a(log) {
  await 0;
  log();
  await null;
}
";
    assert_eq!(fixed(source), source);
    assert_eq!(
        fixed("export const a = async (x) => { await (await x); };\n"),
        "export const a = async (x) => { await x; };\n"
    );
}

#[test]
fn a_single_promise_is_awaited_as_a_whole() {
    assert_eq!(
        fixed("export const a = async (c, p, q) => { await Promise.all([c ? p : q]); };\n"),
        "export const a = async (c, p, q) => { await (c ? p : q); };\n"
    );
}

#[test]
fn an_empty_export_that_makes_the_file_a_module_stays() {
    let rule = "unicorn/require-module-specifiers";
    let source = "const a = 1;\nexport {};\n";
    assert_eq!(fixed_by(rule, "a.ts", source), source);
    assert_eq!(
        fixed_by(rule, "a.ts", "export const a = 1;\nexport {};\n").trim_end(),
        "export const a = 1;"
    );
}

#[test]
fn an_element_that_is_written_to_is_not_read_with_at() {
    let source = "export function a(x: number[], y: number[]) {
  x[x.length - 1]! += 1;
  (x[x.length - 1] as number) = 2;
  [x[x.length - 1]] = y;
  for (x[x.length - 1] of y) y.push(1);
}
";
    assert_eq!(fixed_by("unicorn/prefer-at", "a.ts", source), source);
}

#[test]
fn a_field_that_cannot_hold_a_value_gets_none() {
    let source = "export class A {
  declare a: number;
  b!: number;
  constructor() {
    this.a = 1;
    this.b = 2;
  }
}
export class B {
  constructor() {
    this.c = 1;
  }
  set c(value: number) {
    console.log(value);
  }
}
";
    assert_eq!(
        fixed_by("unicorn/prefer-class-fields", "a.ts", source),
        source
    );
}

#[test]
fn a_string_where_no_template_may_stand_stays() {
    let source = r"import x from './x.json' with { type: 'a\\b' };
export { x as 'c\\d' };
export class A {
  'e\\f' = 1;
  'g\\h'() {}
}
const { 'i\\j': y } = x;
export { y };
";
    assert_eq!(
        fixed_by("unicorn/prefer-string-raw", "a.mjs", source),
        source
    );
}

#[test]
fn a_var_with_a_value_in_a_for_in_loop_stays() {
    let source = "for (var i = 1 in {}) console.log(i);\n";
    assert_eq!(fixed_by("no-var", "a.cjs", source), source);
}

#[test]
fn a_fix_does_not_delete_a_comment_with_the_code() {
    let source = "export const a = (x, y) => {
  switch (x) {
    /* the first */ case 1: /* the only one */
      return [...[y /* a reason */]];
  }
  return { ...(x /* may be missing */ || {}) };
};
";
    let fixed = fixed(source);
    for comment in ["the first", "the only one", "a reason", "may be missing"] {
        assert!(fixed.contains(comment), "{comment}: {fixed}");
    }
}

#[test]
fn a_text_that_is_no_encoding_argument_keeps_its_letters() {
    let rule = "unicorn/text-encoding-identifier-case";
    let source = "export const a = <p>UTF-8</p>;
export const b = (charset) => charset === 'utf-8';
export const c = { 'Content-Type': 'utf-8' };
";
    assert_eq!(fixed_by(rule, "a.jsx", source), source);
    assert_eq!(
        fixed_by(rule, "a.mjs", "fs.readFileSync(file, 'UTF-8');\n"),
        "fs.readFileSync(file, 'utf8');\n"
    );
}

#[test]
fn an_id_that_is_no_selector_is_not_put_in_one() {
    let rule = "unicorn/prefer-query-selector";
    let source = "document.getElementById('a.b');
document.getElementById('1a');
document.getElementById('');
document.getElementById(id);
document.getElementsByClassName('w-1/2');
";
    assert_eq!(fixed_by(rule, "a.js", source), source);
    assert_eq!(
        fixed_by(rule, "a.js", "document.getElementsByClassName('a b');\n"),
        "document.querySelectorAll('.a.b');\n"
    );
}

#[test]
fn calls_of_push_are_joined_only_on_an_array() {
    let rule = "unicorn/prefer-single-call";
    let source = "router.push('/a');\nrouter.push('/b');\n";
    assert_eq!(fixed_by(rule, "a.js", source), source);
    assert_eq!(
        fixed_by(rule, "a.js", "const a = [];\na.push(1);\na.push(2);\n"),
        "const a = [];\na.push(1, 2);\n"
    );
}

#[test]
fn a_missing_attribute_and_a_rendered_text_are_not_read_another_way() {
    let source = "if (node.getAttribute('data-a') === null) node.remove();\n";
    assert_eq!(
        fixed_by("unicorn/prefer-dom-node-dataset", "a.js", source),
        source
    );
    let source = "console.log(node.innerText);\n";
    assert_eq!(
        fixed_by("unicorn/prefer-dom-node-text-content", "a.js", source),
        source
    );
}

#[test]
fn the_message_of_an_expectation_stays() {
    let config = r#"{ "plugins": ["vitest"], "categories": { "correctness": "off" }, "rules": { "vitest/prefer-expect-resolves": "warn" } }"#;
    let source = "import { expect, it } from 'vitest';
it('a', async () => { expect(await b, 'a reason').toBe(1); });
";
    assert_eq!(fixed_file("a.test.js", config, source), source);
}

#[test]
fn a_repair_keeps_the_word_before_it_apart() {
    let rule = "unicorn/no-useless-spread";
    for (source, expected) in [
        (
            "export function a(x) { return[...Object.keys(x)]; }\n",
            "export function a(x) { return Object.keys(x); }\n",
        ),
        (
            "export async function a(x) { return await[...Object.keys(x)]; }\n",
            "export async function a(x) { return await Object.keys(x); }\n",
        ),
        (
            "export function a(x) { return{...Object.fromEntries(x)}; }\n",
            "export function a(x) { return Object.fromEntries(x); }\n",
        ),
    ] {
        assert_eq!(fixed_by(rule, "a.js", source), expected);
    }
}

#[test]
fn a_copy_that_fills_holes_or_reads_getters_stays() {
    let source = "export const a = (f) => [...new Array(3).map(f)];
export const b = (c) => [...(c ? new Array(3) : [])];
export const c = (f) => [...[1, , 2].map(f)];
export const d = (c, f) => ({ ...(c ? { get a() { return f(); } } : {}) });
";
    let rule = "unicorn/no-useless-spread";
    assert_eq!(fixed_by(rule, "a.js", source), source);
}

#[test]
fn calls_of_push_on_a_part_of_an_array_stay_apart() {
    let source = "const [router] = [useRouter()];\nrouter.push('/a');\nrouter.push('/b');\n";
    assert_eq!(
        fixed_by("unicorn/prefer-single-call", "a.js", source),
        source
    );
}

#[test]
fn a_private_field_and_a_public_one_of_the_same_name_are_two() {
    let rule = "unicorn/prefer-class-fields";
    assert_eq!(
        fixed_by(
            rule,
            "a.js",
            "export class A {\n  bar;\n  #bar;\n  constructor() {\n    this.#bar = 1;\n  }\n}\n"
        ),
        "export class A {\n  bar;\n  #bar = 1;\n  constructor() {\n    \n  }\n}\n"
    );
    let source =
        "export class A {\n  accessor bar;\n  constructor() {\n    this.bar = 1;\n  }\n}\n";
    assert_eq!(fixed_by(rule, "a.ts", source), source);
}

#[test]
fn a_dash_before_a_digit_or_a_dash_stays_in_the_name() {
    let rule = "unicorn/prefer-dom-node-dataset";
    let source = "node.setAttribute('data-a-1', x);
node.setAttribute('data-a--b', x);
node.setAttribute('data-a-b', x);
";
    let expected = "node.dataset[\"a-1\"] = x;
node.dataset[\"a-B\"] = x;
node.dataset.aB = x;
";
    assert_eq!(fixed_by(rule, "a.js", source), expected);
}

#[test]
fn a_name_is_put_in_a_selector_as_it_is() {
    let rule = "unicorn/prefer-query-selector";
    let source = "document.getElementsByName(`a\\${b}`);\n";
    assert_eq!(fixed_by(rule, "a.js", source), source);
    assert_eq!(
        fixed_by(
            rule,
            "a.js",
            "document.getElementsByClassName('a\u{a0}b');\n"
        ),
        "document.querySelectorAll('.a\u{a0}b');\n"
    );
}

#[test]
fn the_end_of_the_statement_before_an_empty_export_stays() {
    let rule = "unicorn/require-module-specifiers";
    assert_eq!(
        fixed_by(rule, "a.js", "import a from 'a'\nexport {};(b || a)()\n"),
        "import a from 'a'\n;(b || a)()\n"
    );
}

#[test]
fn at_is_not_written_where_it_does_another_thing() {
    let rule = "unicorn/prefer-at";
    let source = "export const a = new all[all.length - 1]();
export const b = new all[all.length - 1].Part();
export const c = text.charAt(text.length - 1);
";
    assert_eq!(fixed_by(rule, "a.js", source), source);
    assert_eq!(
        fixed_by(
            rule,
            "a.js",
            "export const a = new A(all[all.length - 1]);\n"
        ),
        "export const a = new A(all.at(-1));\n"
    );
}

#[test]
fn a_comment_that_only_moves_to_another_column_does_not_stop_a_repair() {
    let source = "if (all.length > 0) {
  for (const one of all) {
    /*
     * A reason.
     */
    use(one);
  }
}
";
    let expected = "for (const one of all) {
  /*
   * A reason.
   */
  use(one);
}
";
    let rule = "unicorn/no-useless-length-check";
    assert_eq!(fixed_by(rule, "a.js", source), expected);
}

#[test]
fn a_fix_that_can_change_what_the_program_does_is_only_offered() {
    for (rule, source) in [
        (
            "unicorn/prefer-node-protocol",
            "import os from \"os\";\nconsole.log(os);\n",
        ),
        (
            "object-shorthand",
            "export const a = { \"sonic-boom\": function () { return {}; } };\n",
        ),
        (
            "curly",
            "export const a = (b) => {\n  while (b.length) /** @type {() => void} */ (b.shift())();\n};\n",
        ),
        (
            "sort-keys",
            "export const a = { b: 1, a: 2 };\nconsole.log(Object.keys(a));\n",
        ),
        (
            "unicorn/prefer-type-error",
            "export function a(b) {\n  if (b === undefined || Array.isArray(b)) {\n    throw new Error(\"no\");\n  }\n}\n",
        ),
    ] {
        assert_eq!(fixed_by(rule, "a.js", source), source, "{rule}");
    }
}

#[test]
fn a_double_negation_that_narrows_a_type_stays() {
    let source = "export const a = (b: string | null) => (!!b ? b.length : 0);\n";
    assert_eq!(fixed_by("no-implicit-coercion", "a.ts", source), source);
    assert_eq!(
        fixed_by("no-implicit-coercion", "a.js", "export const a = !!b;\n"),
        "export const a = Boolean(b);\n"
    );
}

#[test]
fn a_fix_does_not_ask_for_a_newer_library_of_types() {
    for (rule, source) in [
        (
            "prefer-object-has-own",
            "export const a = (b: object) => Object.prototype.hasOwnProperty.call(b, \"c\");\n",
        ),
        (
            "unicorn/prefer-at",
            "export const a = (b: string[]): string => b[b.length - 1];\n",
        ),
        (
            "unicorn/prefer-string-replace-all",
            "export const a = (b: string) => b.replace(/\"/g, \"c\");\n",
        ),
        (
            "unicorn/prefer-string-trim-start-end",
            "export const a = (b: string) => b.trimLeft();\n",
        ),
        (
            "unicorn/prefer-array-flat-map",
            "export const a = (b: string[]) => b.map((c) => [c]).flat();\n",
        ),
        (
            "unicorn/prefer-string-raw",
            "const a: \"b\\\\c\" = \"b\\\\c\";\nexport { a };\n",
        ),
        (
            "unicorn/prefer-dom-node-dataset",
            "export const a = (b: Element) => b.setAttribute(\"data-c\", \"d\");\n",
        ),
        (
            "typescript/consistent-type-definitions",
            "export type A = { b: string };\n",
        ),
        (
            "unicorn/prefer-bigint-literals",
            "export const a = BigInt(0);\n",
        ),
        (
            "unicorn/no-useless-undefined",
            "export const a = (b: boolean) => {\n  if (b) return undefined;\n  return 1;\n};\n",
        ),
        (
            "preserve-caught-error",
            "export function a(b: () => void) {\n  try {\n    b();\n  } catch (error) {\n    throw new Error(\"no\");\n  }\n}\n",
        ),
    ] {
        assert_eq!(fixed_by(rule, "a.ts", source), source, "{rule}");
    }
    assert_eq!(
        fixed_by(
            "prefer-object-has-own",
            "a.js",
            "export const a = (b) => Object.prototype.hasOwnProperty.call(b, \"c\");\n"
        ),
        "export const a = (b) => Object.hasOwn(b, \"c\");\n"
    );
}

#[test]
fn a_function_keeps_the_name_it_can_be_asked_for() {
    let source = "export const a = (b) => b(function named() { return 1; });\n";
    assert_eq!(fixed_by("prefer-arrow-callback", "a.js", source), source);
    assert_eq!(
        fixed_by(
            "prefer-arrow-callback",
            "a.js",
            "export const a = (b) => b(function () { return 1; });\n"
        ),
        "export const a = (b) => b(() => { return 1; });\n"
    );
}

fn written_by_any_fix(rule: &str, name: &str, source: &str) -> String {
    written_by_a_fix(rule, "\"warn\"", name, source)
}

fn written_by_a_fix(rule: &str, options: &str, name: &str, source: &str) -> String {
    let plugin = rule.split_once('/').map_or("unicorn", |(plugin, _)| plugin);
    let dir = tempfile::tempdir().unwrap();
    let config = format!(
        r#"{{ "plugins": ["{plugin}"], "categories": {{ "correctness": "off" }}, "rules": {{ "{rule}": {options} }} }}"#
    );
    std::fs::write(dir.path().join(name), source).unwrap();
    std::fs::write(dir.path().join(".oxlintrc.json"), config).unwrap();
    let output = Command::new(env!("CARGO_BIN_EXE_rasp"))
        .args(["lint", "--fix", "--fix-suggestions", "--fix-dangerously"])
        .arg(name)
        .current_dir(dir.path())
        .env("RASP_NO_CACHE", "1")
        .output()
        .unwrap();
    let text = String::from_utf8_lossy(&output.stdout);
    assert!(output.status.code() == Some(0), "{rule}: {text}");
    let after = std::fs::read_to_string(dir.path().join(name)).unwrap();
    let is_named = text.contains(rule.rsplit('/').next().unwrap());
    assert!(after != source || is_named, "the finding of {rule} is gone");
    after
}

#[test]
fn no_fix_writes_code_behind_a_line_comment() {
    for (rule, source, fixed) in [
        (
            "typescript/consistent-generic-constructors",
            "export const a // names\n: Map<string, number> = new Map();\n",
            "export const a // names\n = new Map<string, number>();\n",
        ),
        (
            "typescript/prefer-function-type",
            "export type Name = { (): string // the name\n};\n",
            "export type Name = // the name\n() => string;\n",
        ),
        (
            "sort-keys",
            "export const a = { a: 1, c: 2, // two\nb: 3 };\n",
            "export const a = { a: 1, c: 2, // two\nb: 3 };\n",
        ),
        (
            "typescript/prefer-function-type",
            "export type Name = {\r\n  (): string; // the name\r\n};\r\n",
            "export type Name = // the name\r\n() => string;\r\n",
        ),
    ] {
        assert_eq!(written_by_any_fix(rule, "a.ts", source), fixed, "{rule}");
    }
}

#[test]
fn a_fix_after_which_a_file_cannot_be_read_is_left_out() {
    let twice = "export function shop(a, b) {
  if (a) {
    if (b) {
      return 1;
    } else {
      let x = 2;
    }
    var x;
  }
}
";
    let once = "export function till(a) {
  if (a) {
    return 1;
  } else {
    return 2;
  }
}
";
    let fixed_once = once.replace(
        "  } else {\n    return 2;\n  }\n",
        "  }\n    return 2;\n  \n",
    );
    let script = |text: &str| format!("<script>\n{text}</script>\n");
    for (name, source, expected) in [
        (
            "a.js",
            [once, twice].concat(),
            [&fixed_once, twice].concat(),
        ),
        (
            "a.js",
            [twice, once].concat(),
            [twice, &fixed_once].concat(),
        ),
        ("a.vue", script(twice), script(twice)),
    ] {
        let fixed = written_by_any_fix("no-else-return", name, &source);
        assert_eq!(fixed, expected, "{name}");
    }
}

#[test]
fn a_suggestion_keeps_the_comments_in_the_code() {
    for (rule, source) in [
        (
            "unicorn/prefer-logical-operator-over-ternary",
            "export const a = (b, c) => b ? /* known */ b : c;\n",
        ),
        (
            "unicorn/prefer-includes",
            "export const a = (b) => b.indexOf(/* the sign */ 1) /* found */ !== -1;\n",
        ),
    ] {
        assert_eq!(written_by_any_fix(rule, "a.js", source), source, "{rule}");
    }
}

#[test]
fn a_default_import_is_not_named_twice() {
    for source in [
        "import { a } from './shop';\n// the shop\nimport shop from './shop';\nshop(a);\n",
        "import { a } from './shop';\nimport shop from './shop'; // the shop\nshop(a);\n",
    ] {
        let fixed = written_by_any_fix("import/no-duplicates", "a.ts", source);
        assert_eq!(fixed, source);
        let third = format!("import {{ b }} from './shop';\n{source}b();\n");
        let fixed = written_by_any_fix("import/no-duplicates", "a.ts", &third);
        assert_eq!(fixed.matches("import").count(), 2, "{fixed}");
        assert_eq!(fixed.matches("import shop from").count(), 1, "{fixed}");
    }
}

#[test]
fn a_comment_without_words_stops_no_fix() {
    let source = "export const till = {\n  url: \"https://shop.example\",\n  open() {\n    //\n    // Opens\n    //\n  },\n};\n";
    let fixed = written_by_any_fix("sort-keys", "a.js", source);
    assert!(fixed.find("open()") < fixed.find("url:"), "{fixed}");
    assert_eq!(fixed.matches("//").count(), 4, "{fixed}");
}

#[test]
fn no_other_suggestion_takes_the_place_of_one_that_loses_a_comment() {
    let source = "import { forwardRef } from 'react';\nexport const Row = forwardRef(/* row */ (props) => null);\n";
    let fixed = written_by_any_fix("react/forward-ref-uses-ref", "a.jsx", source);
    assert_eq!(fixed, source);
}

#[cfg(unix)]
#[test]
fn a_fix_that_needs_types_keeps_the_comments() {
    use std::os::unix::fs::PermissionsExt as _;
    let removes = " as /* cents */ number";
    for (source, expected) in [
        ("export const a = b as /* cents */ number;\n", None),
        (
            "export const a = b as number; // cents\n",
            Some("export const a = b; // cents\n"),
        ),
    ] {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().canonicalize().unwrap();
        let config = r#"{ "plugins": ["typescript"], "options": { "typeAware": true }, "categories": { "correctness": "off" }, "rules": { "typescript/no-unnecessary-type-assertion": "warn" } }"#;
        std::fs::write(root.join(".oxlintrc.json"), config).unwrap();
        std::fs::write(root.join("a.ts"), source).unwrap();
        let start = source.find(" as").unwrap();
        let end = source.find(';').unwrap();
        assert!(expected.is_some() || source.get(start..end) == Some(removes));
        let found = serde_json::json!({
            "kind": 0,
            "file_path": root.join("a.ts"),
            "rule": "no-unnecessary-type-assertion",
            "range": { "pos": start, "end": end },
            "message": { "id": "unnecessary", "description": "Not needed" },
            "fixes": [{ "text": "", "range": { "pos": start, "end": end } }],
            "suggestions": [],
        })
        .to_string();
        let mut reply = u32::try_from(found.len()).unwrap().to_le_bytes().to_vec();
        reply.push(1);
        reply.extend(found.as_bytes());
        let tools = tempfile::tempdir().unwrap();
        std::fs::write(tools.path().join("reply"), reply).unwrap();
        let tool = tools.path().join("tsgolint");
        let script = format!(
            "#!/bin/sh\ncat > /dev/null\ncat '{}/reply'\n",
            tools.path().display()
        );
        std::fs::write(&tool, script).unwrap();
        std::fs::set_permissions(&tool, std::fs::Permissions::from_mode(0o755)).unwrap();
        let output = Command::new(env!("CARGO_BIN_EXE_rasp"))
            .args(["lint", "--fix", "a.ts"])
            .current_dir(&root)
            .env("RASP_NO_CACHE", "1")
            .env("OXLINT_TSGOLINT_PATH", &tool)
            .output()
            .unwrap();
        let text = String::from_utf8_lossy(&output.stdout);
        assert_eq!(
            std::fs::read_to_string(root.join("a.ts")).unwrap(),
            expected.unwrap_or(source),
            "{text}"
        );
        assert_eq!(text.contains("Not needed"), expected.is_none(), "{text}");
    }
}

#[test]
fn a_fix_joins_no_statement_to_the_line_above() {
    for (rule, source, expected) in [
        (
            "no-extra-boolean-cast",
            "const a = b\n!!(c ? d : e) ? f() : a()\n",
            None,
        ),
        (
            "no-extra-boolean-cast",
            "const a = b\n!!c ? f() : a()\n",
            Some("const a = b\nc ? f() : a()\n"),
        ),
        (
            "no-console",
            "const a = b // the shop\nconsole.log(a);\n[1, 2].forEach(a)\n",
            None,
        ),
        (
            "no-console",
            "const a = b\nconsole.log(a);\nc(a)\n",
            Some("const a = b\n\nc(a)\n"),
        ),
    ] {
        let fixed = written_by_any_fix(rule, "a.js", source);
        assert_eq!(fixed, expected.unwrap_or(source), "{rule}");
    }
}

#[test]
fn a_component_keeps_the_semicolon_of_the_next_line() {
    let source = "const Shop = () => { return <p /> }\n;[1].map(Shop)\n";
    let expected = "const Shop = function() { return <p /> }\n;[1].map(Shop)\n";
    let options = r#"["warn", { "namedComponents": "function-expression" }]"#;
    let rule = "react/function-component-definition";
    assert_eq!(written_by_a_fix(rule, options, "a.jsx", source), expected);
}

#[test]
fn a_fix_writes_the_line_ends_of_its_file() {
    let rule = "import/newline-after-import";
    for end in ["\n", "\r\n"] {
        let source = format!("import a from 'a';{end}a();{end}");
        let expected = format!("import a from 'a';{end}{end}a();{end}");
        assert_eq!(written_by_any_fix(rule, "a.js", &source), expected);
    }
}

#[test]
fn an_import_that_a_decorator_may_read_keeps_its_value() {
    let rule = "typescript/consistent-type-imports";
    let class = |decorator: &str, body: &str| {
        format!("import {{ Till }} from './till';\n{decorator}export class Shop {{ {body} }}\n")
    };
    for read in [
        class("@Injectable() ", "constructor(private till: Till) {}"),
        class("", "@Input() till: Till;"),
        class("", "@Get() open(till: Till) {}"),
        class("", "constructor(@Inject() till: Till) {}"),
    ] {
        assert_eq!(fixed_by(rule, "a.ts", &read), read);
    }
    let plain = class("", "constructor(private till: Till) {}");
    let fixed = plain.replace("import {", "import type {");
    assert_eq!(fixed_by(rule, "a.ts", &plain), fixed);
}

#[test]
fn an_import_with_attributes_is_not_split() {
    let source = "import till, { type Coin, Shop } from './till.json' with { type: 'json' };\nexport const a: Shop = till as Coin;\n";
    let fixed = fixed_by("typescript/consistent-type-imports", "a.ts", source);
    assert_eq!(fixed, source);
}

#[test]
fn an_added_import_stands_below_what_speaks_for_the_whole_file() {
    let fixed = |plugin: &str, name: &str, source: &str| {
        let config = format!(
            r#"{{ "plugins": ["{plugin}"], "categories": {{ "correctness": "off" }}, "rules": {{ "{plugin}/prefer-importing-{plugin}-globals": "warn" }} }}"#
        );
        fixed_file(name, &config, source)
    };
    let code = "describe(\"a\", () => {});\n";
    for (plugin, added) in [
        ("jest", "const { describe } = require('@jest/globals');\n"),
        ("vitest", "import { describe } from 'vitest';\n"),
    ] {
        for above in [
            "",
            "\u{feff}",
            "#!/usr/bin/env node\n",
            "// @ts-nocheck\n",
            "'use strict';\n",
            "#!/usr/bin/env node\n/* @ts-check */\n",
            "/**\n * @jest-environment jsdom\n */\n",
            "/** @vitest-environment jsdom */\n",
            "\u{feff}// @license MIT\n",
        ] {
            assert_eq!(
                fixed(plugin, "a.ts", &format!("{above}{code}")),
                format!("{above}{added}{code}")
            );
        }
        assert_eq!(
            fixed(
                plugin,
                "a.ts",
                &format!("// Sold by the shop\n\n// The box\n{code}")
            ),
            format!("// Sold by the shop\n{added}\n// The box\n{code}")
        );
        assert_eq!(
            fixed(plugin, "a.ts", &format!("/* @ts-check */ {code}")),
            format!("/* @ts-check */\n{added} {code}")
        );
    }
}

#[test]
fn a_line_that_a_fix_removes_leaves_no_empty_line_behind() {
    for (plugin, rule, source) in [
        (
            "import",
            "import/no-duplicates",
            "import b from \"./b\";\nimport { c } from \"./b\";\nb(c);\n",
        ),
        (
            "typescript",
            "typescript/ban-tslint-comment",
            "b();\n// tslint:disable\nc();\n",
        ),
    ] {
        let config = format!(
            r#"{{ "plugins": ["{plugin}"], "categories": {{ "correctness": "off" }}, "rules": {{ "{rule}": "warn" }} }}"#
        );
        let fixed = fixed_file("a.ts", &config, source);
        assert_eq!(fixed.lines().count(), 2, "{fixed}");
        assert_eq!(
            fixed_file("a.ts", &config, &source.replace('\n', "\r\n")),
            fixed.replace('\n', "\r\n")
        );
    }
}

#[test]
fn a_byte_order_mark_is_no_code_beside_a_comment() {
    let config =
        r#"{ "categories": { "correctness": "off" }, "rules": { "no-inline-comments": "error" } }"#;
    let source = "\u{feff}/* The shop */\nexport const a = 1;\n";
    assert_eq!(fixed_file("a.js", config, source), source);
}
