#[path = "../examples/dump/print.rs"]
mod print;

fn unescape(text: &str) -> Vec<u8> {
    let mut bytes = Vec::new();
    let mut rest = text.bytes();
    while let Some(byte) = rest.next() {
        bytes.push(match byte {
            b'\\' => match rest.next() {
                Some(b'n') => b'\n',
                Some(b'x') => {
                    let digits: String = rest.by_ref().take(2).map(char::from).collect();
                    u8::from_str_radix(&digits, 16).unwrap()
                }
                other => other.unwrap(),
            },
            _ => byte,
        });
    }
    bytes
}

#[test]
fn trees_and_tokens_match_rubocop_for_each_version() {
    let mut failures = Vec::new();
    let mut count = 0;
    for case in include_str!("syntax.txt").split("\n@@ ") {
        let mut parts = case.split("\n== ");
        let source = parts.next().unwrap().trim_start_matches("@@ ");
        for part in parts {
            let (versions, expected) = part.trim_end().split_once('\n').unwrap();
            for version in versions.split(' ') {
                count += 1;
                let actual = print::print("a.rb", unescape(source), version.parse().unwrap());
                let matches = if expected == "invalid" {
                    actual.starts_with("INVALID")
                } else {
                    actual.trim_end() == expected
                };
                if !matches {
                    failures.push(format!("{version} {source}\n{expected}\n{actual}"));
                }
            }
        }
    }
    assert!(count > 3200);
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}
