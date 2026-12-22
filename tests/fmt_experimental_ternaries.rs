#![cfg(feature = "js")]

use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};

const JS: &str = r#"const short = a ? b : c;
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

const COMMENTS: &str = r#"const value = condition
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
"#;

const TS: &str = r#"type Short<T> = T extends string ? 1 : 2;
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

const TSX: &str = r#"const App = () => (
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

const OPTIONS: &[&str] = &[
    "",
    "printWidth: 40\n",
    "tabWidth: 4\n",
    "useTabs: true\nsemi: false\n",
    "experimentalOperatorPosition: start\nsingleQuote: true\n",
];

fn prettier() -> PathBuf {
    if let Some(path) = std::env::var_os("RASP_PARITY_PRETTIER") {
        return PathBuf::from(path);
    }
    let names: &[&str] = if cfg!(windows) {
        &["prettier.cmd", "prettier.exe"]
    } else {
        &["prettier"]
    };
    std::env::var_os("PATH")
        .map_or_default(|paths| {
            std::env::split_paths(&paths)
                .flat_map(|dir| names.iter().map(move |name| dir.join(name)))
                .collect::<Vec<_>>()
        })
        .into_iter()
        .find(|path| path.is_file())
        .unwrap_or_else(|| panic!("prettier must be installed to run the parity tests"))
}

fn run(program: &Path, prefix: &[&str], options: &str, name: &str, text: &str) -> Output {
    let dir = tempfile::tempdir().unwrap_or_else(|error| panic!("{error}"));
    let root = dir.path();
    std::fs::create_dir_all(root.join(".git")).unwrap_or_else(|error| panic!("{error}"));
    std::fs::write(
        root.join(".prettierrc"),
        format!("experimentalTernaries: true\n{options}"),
    )
    .unwrap_or_else(|error| panic!("{error}"));
    let mut child = Command::new(program)
        .args(prefix)
        .args(["--stdin-filepath", name])
        .current_dir(root)
        .env("NO_COLOR", "1")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap_or_else(|error| panic!("{}: {error}", program.display()));
    child
        .stdin
        .take()
        .unwrap_or_else(|| panic!("no stdin"))
        .write_all(text.as_bytes())
        .unwrap_or_else(|error| panic!("{error}"));
    child
        .wait_with_output()
        .unwrap_or_else(|error| panic!("{error}"))
}

fn format_stdin(program: &Path, prefix: &[&str], options: &str, name: &str, text: &str) -> String {
    let output = run(program, prefix, options, name, text);
    assert_eq!(
        output.status.code(),
        Some(0),
        "{} refused {name}: {}",
        program.display(),
        String::from_utf8_lossy(&output.stderr)
    );
    String::from_utf8_lossy(&output.stdout).into_owned()
}

fn rasp(options: &str, name: &str, text: &str) -> String {
    format_stdin(
        Path::new(env!("CARGO_BIN_EXE_rasp")),
        &["fmt"],
        options,
        name,
        text,
    )
}

fn assert_matches_prettier(name: &str, text: &str) {
    for options in OPTIONS {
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
    assert_eq!(rasp(options, name, text), expected, "{text}");
    assert_eq!(rasp(options, name, expected), expected, "{expected}");
}

#[test]
fn ternaries_match_prettier() {
    assert_matches_prettier("ternaries.js", JS);
    assert_matches_prettier("comments.js", COMMENTS);
}

#[test]
fn conditional_types_match_prettier() {
    assert_matches_prettier("types.ts", TS);
}

#[test]
fn jsx_ternaries_match_prettier() {
    assert_matches_prettier("element.tsx", TSX);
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
