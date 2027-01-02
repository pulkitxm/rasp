use std::process::Command;

fn run(name: &str, rule: &str, source: &str, fix: bool) -> (String, String) {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join(name), source).unwrap();
    std::fs::write(
        dir.path().join(".oxlintrc.json"),
        format!(
            r#"{{ "plugins": ["unicorn", "react-perf"], "categories": {{ "correctness": "off" }}, "rules": {{ "{rule}": "warn" }} }}"#
        ),
    )
    .unwrap();
    let output = Command::new(env!("CARGO_BIN_EXE_rasp"))
        .arg("lint")
        .args(fix.then_some("--fix"))
        .arg(name)
        .current_dir(dir.path())
        .output()
        .unwrap();
    let text = format!(
        "{}{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    assert_eq!(output.status.code(), Some(0), "{source}\n{text}");
    (
        text,
        std::fs::read_to_string(dir.path().join(name)).unwrap(),
    )
}

fn assert_silent(name: &str, rule: &str, message: &str, sources: &[&str]) {
    for source in sources {
        let (text, _) = run(name, rule, source, false);
        assert!(!text.contains(message), "{source}\n{text}");
    }
}

fn assert_reported(name: &str, rule: &str, message: &str, sources: &[&str]) {
    for source in sources {
        let (text, _) = run(name, rule, source, false);
        assert!(text.contains(message), "{source}\n{text}");
    }
}

const SPREAD: &str = "unicorn/no-useless-spread";
const COPY: &str = "creates a new array unnecessarily";

#[test]
fn a_spread_that_takes_a_text_apart_is_not_useless() {
    assert_silent(
        "a.ts",
        SPREAD,
        COPY,
        &[
            "export const a = (text: string) => [...text.slice(0, 2)].filter((c) => c === 'a');\n",
            "export const a = (text: string | string[]) => [...text.slice(1)];\n",
            "export const a = (text?: string) => [...text!.slice(1)];\n",
            "export const a = (text: 'ab' | 'cd') => [...text.concat('!')];\n",
            "export const a = <T extends string>(text: T) => [...text.slice(1)];\n",
            "export const a = (text: unknown) => [...(text as string).slice(1)];\n",
            "type Name = string;\nexport const a = (text: Name) => [...text.slice(1)];\n",
            "export const a = ({ text }: { text: string }) => [...text.slice(1)];\n",
            "interface Props { text: string }\nexport const a = (props: Props) => [...props.text.slice(1)];\n",
            "interface Props { text?: string }\nexport const a = ({ text: other = '' }: Props) => [...other.slice(1)];\n",
            "export class A {\n  text: string = '';\n  a() {\n    return [...this.text.slice(1)];\n  }\n}\n",
            "const name = (): string => 'ab';\nexport const a = () => [...name().slice(1)];\n",
            "export const a = (c: boolean, text: string) => [...(c ? text.slice(1) : text.slice(2))];\n",
            "export const a = (text: string) => [...text.slice(1).slice(1)];\n",
            "export const a = (p: { v: string } | { v: string[] }) => [...p.v.slice(1)];\n",
            "type Name = string & { kind: 'name' };\nexport const a = (name: Name) => [...name.slice(1)];\n",
            "export const a = (p: { v: string[] } | { v: string }) => [...p.v.slice(1)];\n",
        ],
    );
}

#[test]
fn a_spread_of_a_value_that_is_a_text_is_not_useless_without_types() {
    assert_silent(
        "a.js",
        SPREAD,
        COPY,
        &[
            "export const a = (x) => [...x.trim().slice(1)];\n",
            "export const a = (x) => [...`${x}!`.slice(1)];\n",
            "export const a = (x) => [...String(x).slice(1)];\n",
            "export const a = (x) => [...x.join('').slice(1)];\n",
            "const text = 'abc';\nexport const a = [...text.slice(1)];\n",
            "export const a = (text = '') => [...text.slice(1)];\n",
        ],
    );
}

#[test]
fn a_spread_that_turns_bytes_or_an_iterator_into_an_array_is_not_useless() {
    assert_silent(
        "a.ts",
        SPREAD,
        COPY,
        &[
            "export const a = (bytes: Uint8Array) => [...bytes.slice(1)];\n",
            "export const a = (bytes: Uint8Array) => [...bytes.map((byte) => byte + 1)];\n",
            "const bytes = new Uint8Array(4);\nexport const a = [...bytes.slice(1)];\n",
            "export const a = (all: IterableIterator<number>) => [...all.filter(Boolean)];\n",
        ],
    );
}

#[test]
fn a_spread_that_copies_an_array_is_still_reported() {
    assert_reported(
        "a.ts",
        SPREAD,
        COPY,
        &[
            "export const a = (list: string[]) => [...list.slice(1)];\n",
            "export const a = (list: readonly string[]) => [...list.concat('a')];\n",
            "export const a = (list: Array<string>) => [...list.map((x) => x)];\n",
            "export const a = (text: string) => [...text.split('')];\n",
            "export const a = (text: string) => [...text.split('').slice(1)];\n",
            "interface Props { list: string[]; text: string }\nexport const a = (props: Props) => [...props.list.slice(1)];\n",
            "export const a = (list) => [...list.slice(1)];\n",
            "const list = list.slice(1);\nexport const a = [...list.slice(1)];\n",
            "type A = A | A | A;\nexport const a = (list: A) => [...list.slice(1)];\n",
        ],
    );
}

#[test]
fn a_copy_of_a_text_or_of_bytes_does_not_become_an_array() {
    let rule = "unicorn/prefer-spread";
    let message = "Prefer the spread operator";
    for source in [
        "export const a = (text: string) => text.slice();\n",
        "export const a = (text: string | string[]) => text.slice(0);\n",
        "export const a = (text: string) => text.concat('!');\n",
        "export const a = (bytes: Uint8Array) => bytes.slice();\n",
        "export const a = (data: Blob) => data.slice(0);\n",
    ] {
        let (text, after) = run("a.ts", rule, source, true);
        assert!(!text.contains(message), "{source}\n{text}");
        assert_eq!(after, source);
    }
    assert_reported(
        "a.ts",
        rule,
        message,
        &[
            "export const a = (list: string[]) => list.slice();\n",
            "export const a = (list: string[]) => list.concat('a');\n",
        ],
    );
}

#[test]
fn a_text_that_is_searched_does_not_become_a_set() {
    let rule = "unicorn/prefer-set-has";
    let message = "should be a `Set`";
    assert_silent(
        "a.ts",
        rule,
        message,
        &[
            "export const a = (text: string) => {\n  const part = text.slice(1);\n  return (x: string) => part.includes(x);\n};\n",
        ],
    );
    assert_reported(
        "a.ts",
        rule,
        message,
        &[
            "export const a = (list: string[]) => {\n  const part = list.slice(1);\n  return (x: string) => part.includes(x);\n};\n",
        ],
    );
}

#[test]
fn a_text_as_a_prop_is_not_a_new_array() {
    let rule = "react-perf/jsx-no-new-array-as-prop";
    let message = "should not contain Arrays";
    assert_silent(
        "a.tsx",
        rule,
        message,
        &[
            "export const A = ({ title }: { title: string }) => <B title={title.concat('!')} />;\n",
            "export const A = ({ title }: { title: string }) => {\n  const text = title.concat('!');\n  return <B title={text} />;\n};\n",
        ],
    );
    assert_reported(
        "a.tsx",
        rule,
        message,
        &[
            "export const A = ({ list }: { list: string[] }) => <B list={list.concat('!')} />;\n",
            "export const A = ({ list }: { list: string[] }) => <B list={list.map(String)} />;\n",
        ],
    );
}
