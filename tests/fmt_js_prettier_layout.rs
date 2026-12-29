#![cfg(feature = "js")]

use std::path::Path;

#[path = "support/prettier_options.rs"]
mod prettier_options;

use prettier_options::{
    assert_formats_to, assert_matches_prettier, assert_same, format_stdin, prettier,
};

const COMMENTS_AROUND_SEPARATORS_BEHIND_A_BRACKET: &str = "[a];
b()
// c
; // d

e;
[f](g
// h
, // i

j);
[k](l

// m
, // n
o);
p(q

// r
, // s
t);
u = [v

// w
, // x
y, y()];
u = [v
// w
, // x

y, y()];
";

const EXPERIMENTAL_TERNARIES_IN_JSX: &str =
    "x = <div>{a ? (b ? <c/> : <d><e/><f/></d>) : <g/>}</div>;
x = <div>{a ? (b ? <c/> : <d/>) : <e><f/><g/></e>}</div>;
x = /**
 * a
 */ b ? -1 : {};
x = <a.b/> ? c : ddddddddddddddddddddddddddddddddddddddddddddddddddddddddddddddddddddddddddddddd;
";

const COMMENTS_IN_AN_IMPORT_TYPE: &str = "let a: import(/* one */ \"b\" /* two */).C<D>;
let e: import(\"f\" // three
).G;
let h: import(/* four */ \"i\", { with: { \"resolution-mode\": \"import\" } }).J;
let k: import(\"l\", { with: { \"resolution-mode\": \"require\" } }).M;
let n: import(\"o\", // five
{ with: { \"resolution-mode\": \"require\" } }).P;
";

const TABS_IN_TEXT: &str =
    "foo(\"aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa	aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa\", b);
foo(\"aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa	aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa\", b);
foo(\"aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa	aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa\", b);
foo(\"aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa	aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa\", b);
foo(`aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa	aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa`, b);
";

const NESTED_EMPTY_BLOCKS: &str = "function f() {{}}
() => {{} a};
class A { b() {{}} static {{}} }
for (;;) {}
try {} catch {}
try {} catch {} finally {}
";

const NESTED_TERNARIES_IN_ATTRIBUTES: &str = "x = <A b={a ? b : c ? d : () => { e; }} />;
x = <A>{a ? (b ? <B/> : c ? <C/> : <D><E/></D>) : null}</A>;
x = <A>{a ? b : c ? d : <D><E/></D>}</A>;
x = <A>{a ? <B><E/></B> : c ? (d ? <F/> : <D><E/></D>) : <D><E/></D>}</A>;
x = <A b={a ? b : c ? d : e} />;
x = <A b={a ? (c ? d : () => { e; }) : f} />;
x = <A b={a ? (c ? d : e ? f : () => { e; }) : f} />;
x = <A b={a ? b : () => { e; }} />;
x = <A b={[a ? b : c ? d : () => { e; }]} />;
x = <A>{[a ? b : c ? d : () => { e; }]}</A>;
";

const PRIVATE_NAMES_IN_FRONT_OF_IN: &str = "const has = (obj) => #aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa in objjjjjjjjjj;
class A { #a; b(c) { return #aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa in objjjjjjjjjj; } }
class A { b(c) { x = #aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa in objjjjjjjjjj; } }
class A { b(c) { x = #aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa in c && #aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa in objjjjjjjjjj; } }
class A { b(c) { if (#aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa in objjjjjjjjjj) {} } }
class A { b(c) { ffffffff(#aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa in objjjjjjjjjj); } }
class A { b(c) { x = { a: #aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa in objjjjjjjjjj}; } }
class A { b(c) { x = !(#aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa in objjjjjjjjjj); } }
class A { b(c) { x = #aaaa in objjjjjjjjjj in ccccccccccccccccccccccccc; } }
class A { b(c) { x = #aaaa in objjjjjjjjjj + cccccccc * d; } }
class A { b(c) { x = (#aaaa in objjjjjjjjjj) + cccccccc * d; } }
class A { b(c) { x = (#aaaa in objjjjjjjjjj) == cccccccc; } }
class A { b(c) { x = #aaaa in objjjjjjjjjj == cccccccc; } }
class A { b(c) { x = #aaaa // c
in objjjjjjjjjj; } }
class A { b(c) { x = #aaaa /* c */ in /* d */ objjjjjjjjjj; } }
class A { b(c) { x = #aaaa in // c
 objjjjjjjjjj; } }
class A { b(c) { x = #aaaa in\x20
 // c
 objjjjjjjjjj; } }
class A { b(c) { x = (#aaaa in b).c; for (var i = (#a in b); ;) {} } }
class A { b(c) { x = #aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa in objjjjjjjjjj ? 1111 : 2; } }
class A { b(c) { x = (#aaaa in objjjjjjjjjj) instanceof cccccccc; } }
class A { b(c) { return (#aaaa in objjjjjjjjjj && a) || #b in c || d; } }
class A { b(c) { return #aaaa in {b: 1}; return #aaaa in [ccccccccccccccccccccccccccccccccccccccccccccc, dddddddddddddddddddddd]; } }
class A { b(c) { x = #aaaa
 // d
in objjjjjjjjjj; } }
";

const ASSIGNMENTS_IN_AN_ARROW_BODY: &str = "subscribe(() => (theBufferOfTheWindowedOperator = theClosingSubscriberOfTheOperator = null));
subscribe(() => (theBufferOfTheOperator = theClosingSubscriberOfTheWindowedOperatorOfTheStream = null));
subscribe(() => (buffer = closing = null));
a = b = theClosingSubscriberOfTheWindowedOperatorOfTheStreamOfTheSource = theValue;
";

const NEW_BEHIND_A_SHORT_KEY: &str = "x = { b: new B
// 1
(), c };
const a = new (b/* 7
 x */ )
// 4
();
a = new B /* c */
// 4
();
b = new B
/* c */
();
x = { bbbbbb: new B
// 1
(), c };
";

const ARROW_CHAINS_BEHIND_A_WIDE_NAME: &str = "const aWideNameaWideNameaWideNameaWideNameaWideNameaWideNameaWideNameaWideNameaWideName = (...filters) => (update) => { a };
a.aWideNameaWideNameaWideNameaWideNameaWideNameaWideNameaWideNameaWideNameaWideName = (a) => (b) => c;
/** cccccccccccccccccccccccccccccccccccccccccccccccccccccccccccc */ const allOf = (...filters) => (update) => { a };
";

const ARROW_CHAINS_BEHIND_A_PARENTHESIS: &str = "f((a) => /**
 * e
 */ (c) => { a });
f((a) =>
/* c */
 (c) => (d) => { a });
f((error) => ({aaaaaaaaaaaaaaaaaaaaaaaaaa, bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb}) => (ccccccc) => { a });
f((error) => (aaa) => /* c */ ({aaaaaaaaaaaaaaaaaaaaaaaaaa, bbbbbbbbbbbbbbbbbbbbbbbbbbbb}) => (ccccccc) => { a });
";

const CELLS_OF_JEST_TABLES: &str = "test.each`a
${<c
/* c1 */
>f</c>}`(\"b\", () => {});
test.each`a|b
${x + aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa + bbbbbbbbbbbbbbbbbbbbbbbbbbbbb}|${a // c
}
${a.b.c().d(() => 1).e(function() { return 1 }).f()}|${/* c */ b}
`(\"b\", () => {});
test.each`a
${[{a: 1, b: 2}, {c: 3, d: 4}]}
`(\"b\", () => { x = [{a: 1, b: 2}, {c: 3, d: 4}] });
test.each`a
${() => { b }}`(\"b\", () => {});
";

const CHAINS_IN_THE_CALLEE_OF_NEW: &str = "abc = new (b.c().d().e())
// 1
();
abc = new (wrapper.find().prop().aa().bb())
// 1
();
abc = new (a`
b`)
// 1
();
abc = new (b.c())
// 1
();
abc = new (b.c().d())
// 1
();
";

const TEMPLATES_IN_JEST_CELLS: &str = "test.each`a
${`x
${() => { b }}`}`(\"f\", () => {});
";

const SEQUENCES_BEHIND_EXPORT_DEFAULT: &str = "export default ((function ( ) {}  .a), b);
";

#[test]
fn an_empty_line_around_a_separator_is_the_one_of_its_list() {
    assert_matches_prettier("a.js", COMMENTS_AROUND_SEPARATORS_BEHIND_A_BRACKET);
}

#[test]
fn experimental_ternaries_in_jsx_keep_their_empty_line() {
    assert_same(
        r#"{"endOfLine":"auto","experimentalTernaries":true}"#,
        "a.jsx",
        EXPERIMENTAL_TERNARIES_IN_JSX,
    );
}

#[test]
fn an_import_type_breaks_like_a_call() {
    assert_matches_prettier("a.ts", COMMENTS_IN_AN_IMPORT_TYPE);
}

#[test]
fn a_tab_in_a_string_has_no_width() {
    assert_matches_prettier("a.js", TABS_IN_TEXT);
}

#[test]
fn an_empty_block_in_a_function_takes_two_lines() {
    assert_matches_prettier("a.js", NESTED_EMPTY_BLOCKS);
}

#[test]
fn experimental_ternaries_in_jsx_attributes_have_one_line_break_at_the_end() {
    for options in [
        r#"{"endOfLine":"auto","experimentalTernaries":true}"#,
        r#"{"endOfLine":"auto","experimentalTernaries":true,"printWidth":40}"#,
    ] {
        assert_same(options, "a.tsx", NESTED_TERNARIES_IN_ATTRIBUTES);
    }
}

#[test]
fn a_check_for_a_private_name_breaks_like_any_other_operation() {
    assert_matches_prettier("a.js", PRIVATE_NAMES_IN_FRONT_OF_IN);
}

#[test]
fn two_assignments_in_an_arrow_body_break_together() {
    assert_matches_prettier("a.js", ASSIGNMENTS_IN_AN_ARROW_BODY);
}

#[test]
fn new_behind_a_short_key_stays_on_its_line() {
    assert_matches_prettier("a.js", NEW_BEHIND_A_SHORT_KEY);
}

#[test]
fn an_arrow_chain_behind_a_wide_name_leaves_an_empty_line() {
    assert_matches_prettier("a.js", ARROW_CHAINS_BEHIND_A_WIDE_NAME);
}

#[test]
fn an_arrow_chain_behind_a_parenthesis_is_not_indented() {
    assert_matches_prettier("a.js", ARROW_CHAINS_BEHIND_A_PARENTHESIS);
}

#[test]
fn the_cells_of_a_jest_table_keep_their_line_breaks() {
    assert_matches_prettier("a.jsx", CELLS_OF_JEST_TABLES);
}

#[test]
fn a_jest_table_keeps_the_line_breaks_of_crlf_files() {
    for options in [r#"{"endOfLine":"crlf"}"#, r#"{"endOfLine":"auto"}"#] {
        for text in [
            "test.each`a\r\n${`x\r\ny`}`(\"b\", () => {});\r\n",
            "test.each`a | b\r\n${() => { b }} | ${1}`(\"b\", () => {});\r\n",
        ] {
            assert_same(options, "a.js", text);
        }
    }
}

#[test]
fn a_script_with_a_byte_order_mark_can_start_with_a_hashbang() {
    let options = r#"{"endOfLine":"auto"}"#;
    for text in [
        "\u{feff}#!/usr/bin/env node\na  = 1\n",
        "\u{feff}foo(aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa, bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb)\n",
        "\u{feff}\n\n",
        "\u{feff}",
    ] {
        assert_same(options, "a.js", text);
    }
}

#[test]
fn a_chain_in_the_callee_of_new_breaks_on_the_line_of_the_equals_sign() {
    assert_matches_prettier("a.js", CHAINS_IN_THE_CALLEE_OF_NEW);
}

#[test]
fn templates_in_the_cells_of_a_jest_table_are_indented() {
    assert_matches_prettier("a.js", TEMPLATES_IN_JEST_CELLS);
}

#[test]
fn several_expressions_behind_export_default_have_one_pair_of_parentheses() {
    assert_matches_prettier("a.js", SEQUENCES_BEHIND_EXPORT_DEFAULT);
}

#[test]
fn let_in_front_of_as_keeps_its_parentheses_in_the_head_of_a_loop() {
    for text in ["for ((let) as B;;);\n", "for ((let as B);;);\n"] {
        assert_formats_to("a.ts", text, "for ((let) as B; ;);\n");
    }
}

const TERNARIES: &str = r#"const short = a ? b : c;
const animalName = canBark ? isScary ? "wolf" : "dog" : canMeow ? "cat" : "probably a bunny";
const message = i % 3 === 0 && i % 5 === 0 ? "fizzbuzz" : i % 3 === 0 ? "fizz" : i % 5 === 0 ? "buzz" : String(i);
const long = someValue.withALongName.andMore !== undefined && other ? consequentExpression : alternateExpression;
const lone = isLoading ? null : makeSomethingVeryLongHere(withArguments, andMoreArguments, andEvenMoreArgs);
const { first, second } = isReady ? await loadEverything({ now: true }) : await loadNothing({ now: false, late });
target.property.name = condition.one ? { key: "value", another: "value" } : { key: "other", another: "other" };
const nestedTest = (a ? b : c) ? d : e;
const text = condition ? `
  template` : someOtherTemplateFunction(withAnArgument, andAnotherArgument, last);
const fn = (value) => value === undefined ? computeTheDefaultValueOfThis(value) : normalizeTheValue(value);
const curried = (a) => (b) => a.isSomething && b.isSomethingElse ? firstResultOfTheCall(a) : secondResult(b);
call(argument, isEnabled ? { enabled: true, with: "options" } : { enabled: false, without: "options", a });
call(isEnabled ? firstArgumentWithALongName.property : secondArgumentWithALongName.property.another);
const member = (isEnabled ? firstObjectWithALongName : secondObjectWithALongName).property.method(argument);
const spread = { ...(isEnabled ? { enabled: true, with: "options" } : {}), key: isEnabled ? longValue(1) : longValue(2) };
const binary = first + (isEnabled ? consequentExpression.property : alternateExpression.property) + last.one;
const awaited = await (isEnabled ? consequentExpression.property.call() : alternateExpression.property.call());
class Box {
  field = this.isEnabled && this.isVisible ? this.computeTheConsequent() : this.computeTheAlternate(1);
  get(value) {
    if (value ? firstConditionWithALongName(value) : secondConditionWithALongName(value, other, more)) {
      throw value.isError && value.isFatal ? new FatalError(value.message) : new RecoverableError(value.message);
    }
    return value.isSomething && value.isSomethingElse ? firstResultOfTheCall(value) : secondResult(value, 1);
  }
  chain(value) {
    return value === 1 ? "one" : value === 2 ? "two" : "many and many more than anyone could count today";
  }
}
isEnabled && isVisible.andSomethingElse.thatIsLong ? startEverything(now, later) : stopEverything(now, later);
"#;

const COMMENTS_AROUND_TERNARIES: &str = "const value = condition
  // about the consequent
  ? consequent
  // about the alternate
  : alternate;
const trailing = condition // about the condition
  ? consequent // after the consequent
  : alternate; // after the alternate
const blocks = condition /* a */ ? /* b */ consequent /* c */ : /* d */ alternate;
const multi = condition ? consequent : other.alternate(/* one
two */ 1);
const chain = first ? 1
  // the second
  : second ? 2
  // the rest
  : 3;
call(
  // about the argument
  condition ? consequent : alternate,
);
const cast = condition ? /** @type {A} */ (consequent) : /** @type {B} */ (alternate);
";

const CONDITIONAL_TYPES: &str = r#"type Short<T> = T extends string ? 1 : 2;
type Name<T> = T extends string ? "string" : T extends number ? "number" : T extends boolean ? "boolean" : "object";
type Long<T> = T extends { withALongName: infer Property; another: string } ? Property : NeverMind<T, string>;
type Union<T> = T extends "first member" | "second member" | "third member" | "fourth member" | "fifth" ? T : never;
type Nested<T> = T extends string ? (T extends "a" ? FirstResultOfTheType : SecondResultOfTheType) : ThirdResult;
type Mapped<T> = T extends { [K in keyof T]: string } ? FirstResultOfTheTypeWithALongName : SecondResultOfTheType;
type InArray<T> = (T extends string ? FirstResultOfTheTypeWithALongName : SecondResultOfTheTypeWithALongName)[];
function choose<T>(value: T): T extends string ? FirstResultOfTheTypeWithALongName : SecondResultOfTheTypeWithA {}
const asserted = (isEnabled ? firstValueWithALongName.property : secondValueWithALongName.property) as Something;
const typed: Record<string, number> = isEnabled ? { first: 1, second: 2, third: 3 } : { fourth: 4, fifth: 5 };
"#;

const TERNARIES_IN_JSX: &str = r#"const App = () => (
  <div className={isEnabled ? "a long class name for enabled" : "a long class name for disabled things"}>
    {isLoading ? <Spinner /> : null}
    {isLoading ? null : <Content first={first} second={second} third={third} fourth={fourth} />}
    {isLoading ? <Spinner size="large" label="Loading the content" /> : <Content first={first} second={second} />}
    {isLoading ? <Spinner /> : isEmpty ? <Empty text="There is nothing here" /> : <Content first={first} />}
    {isLoading ? "Loading the whole content of this page" : renderTheContent(withTheFirst, andTheSecond)}
    {isLoading && (isSlow ? <Spinner size="large" label="Still loading" /> : <Spinner size="small" label="Loading" />)}
    {
      // about the ternary
      isLoading ? <Spinner /> : <Content />
    }
    {isLoading ? (
      // about the spinner
      <Spinner />
    ) : (
      <Content />
    )}
  </div>
);
const element = isLoading ? <Spinner size="large" label="Loading the content" /> : <Content first={first} />;
"#;

const OPTIONS_WITH_TERNARIES: &[&str] = &[
    "",
    "printWidth: 40\n",
    "tabWidth: 4\n",
    "useTabs: true\nsemi: false\n",
    "experimentalOperatorPosition: start\nsingleQuote: true\n",
];

fn rasp(options: &str, name: &str, text: &str) -> String {
    format_stdin(
        Path::new(env!("CARGO_BIN_EXE_rasp")),
        &["fmt"],
        options,
        name,
        text,
    )
}

fn assert_all_match_prettier(name: &str, text: &str) {
    for options in OPTIONS_WITH_TERNARIES {
        let options = &format!("experimentalTernaries: true\n{options}");
        let expected = format_stdin(&prettier(), &[], options, name, text);
        let actual = rasp(options, name, text);
        assert_eq!(actual, expected, "{name} with {options:?}");
        let again = rasp(options, name, &actual);
        assert_eq!(
            again, actual,
            "{name} with {options:?} changes on a second run"
        );
    }
}

fn assert_prints(options: &str, name: &str, text: &str, expected: &str) {
    let options = &format!("experimentalTernaries: true\n{options}");
    assert_eq!(rasp(options, name, text), expected, "{text}");
    assert_eq!(rasp(options, name, expected), expected, "{expected}");
}

#[test]
fn ternaries_match_prettier() {
    assert_all_match_prettier("ternaries.js", TERNARIES);
    assert_all_match_prettier("comments.js", COMMENTS_AROUND_TERNARIES);
}

#[test]
fn conditional_types_match_prettier() {
    assert_all_match_prettier("types.ts", CONDITIONAL_TYPES);
}

const CONDITIONAL_TYPES_BEHIND_A_LONE_SIGN: &str = "type A = Bbbbbbbbbbbbbbbbbbbbbbbbbbbb extends Ccccccccccccccccccccccccccc ? (| (D extends E ? F : G)) : (& (H extends I ? J : K));
type B = (| (D extends E ? F : G)) extends (& (H extends I ? J : K)) ? L : M;
type C = Aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa extends (& (Bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb | Ccccccccccccccccccccccc)) ? D : E;
type D = A extends (| { [K in T]: V }) ? B : C;
type E = (| F<G>) extends H ? I : J;
";

#[test]
fn conditional_types_behind_a_lone_sign_match_prettier() {
    assert_all_match_prettier("types.ts", CONDITIONAL_TYPES_BEHIND_A_LONE_SIGN);
    assert_matches_prettier("types.ts", CONDITIONAL_TYPES_BEHIND_A_LONE_SIGN);
}

#[test]
fn jsx_ternaries_match_prettier() {
    assert_all_match_prettier("element.tsx", TERNARIES_IN_JSX);
}

#[test]
fn a_broken_condition_does_not_become_a_call() {
    let options = "semi: false\n";
    for (before, after) in [
        ("start();", "start()\n;("),
        ("const f = function () {};", "const f = function () {}\n;("),
        ("if (x) start();", "if (x) start()\n;("),
        ("\"use strict\";", "\"use strict\"\n;("),
        ("function f() {}", "function f() {}\n("),
        ("let x;", "let x\n("),
        ("import a from \"a\";", "import a from \"a\"\n("),
        ("", "("),
    ] {
        assert_prints(
            options,
            "statement.js",
            &format!("{before}\n(a ? b : c) ? d : e;\n"),
            &format!("{after}\n  a ? b : c\n) ?\n  d\n: e\n"),
        );
    }
}

#[test]
fn comments_in_a_condition_stay_where_they_are() {
    assert_prints(
        "",
        "empty.js",
        "const value = list(/* all */) ? some : [/* none */] ? a : none;\n",
        "const value =\n  list(/* all */) ? some\n  : [/* none */] ? a\n  : none;\n",
    );
    assert_prints(
        "",
        "cast.js",
        "check(/** @type {Host} */ (node).firstElementChild.shadowRoot.activeElement.isConnected ? node : null);\n",
        "check(\n  /** @type {Host} */ (node).firstElementChild.shadowRoot.activeElement\n    .isConnected ?\n    node\n  : null,\n);\n",
    );
    assert_prints(
        "",
        "nested.js",
        "const value = a ? (b ? c : (d\n  // about d\n  )) : e;\n",
        "const value =\n  a ?\n    b ? c\n    : d\n    // about d\n  : e;\n",
    );
}
