mod support;

use support::dump;

fn hash(text: &str) -> u64 {
    text.bytes().fold(0xcbf2_9ce4_8422_2325, |hash, byte| {
        (hash ^ u64::from(byte)).wrapping_mul(0x0100_0000_01b3)
    })
}

#[cfg(test)]
fn unescape(text: &str) -> String {
    let mut out = String::new();
    let mut rest = text.chars();
    while let Some(c) = rest.next() {
        if c != '\\' {
            out.push(c);
            continue;
        }
        match rest.next() {
            Some('n') => out.push('\n'),
            Some('r') => out.push('\r'),
            Some('t') => out.push('\t'),
            Some('{') => {
                let digits: String = rest.by_ref().take_while(|&c| c != '}').collect();
                let code = u32::from_str_radix(&digits, 16).unwrap();
                out.push(char::from_u32(code).unwrap());
            }
            other => out.extend(other),
        }
    }
    out
}

#[test]
fn builds_the_expected_trees() {
    let cases: Vec<&str> = include_str!("golden/trees.txt")
        .split("#### ")
        .skip(1)
        .collect();
    assert!(cases.len() > 100);
    for case in cases {
        let (name, case) = case.split_once('\n').unwrap();
        let (source, expected) = case.split_once("==>\n").unwrap();
        let actual = dump(source, false).unwrap_or_else(|error| error.message);
        assert_eq!(actual, expected, "{name}: {source}");
    }
}

#[test]
fn agrees_on_every_snippet() {
    let mut wrong = Vec::new();
    for line in include_str!("golden/verdicts.txt").lines() {
        let (expected, source) = line.split_once(' ').unwrap();
        let actual = dump(&unescape(source), true).map_or_else(
            |_| "rejected".to_owned(),
            |dump| format!("{:016x}", hash(&dump)),
        );
        if actual != expected {
            wrong.push(source);
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

#[test]
fn survives_truncated_sources() {
    for line in include_str!("golden/verdicts.txt").lines().step_by(7) {
        let source = unescape(line.split_once(' ').unwrap().1);
        for end in (0..source.len()).filter(|&end| source.is_char_boundary(end)) {
            let head = source.split_at(end).0;
            if let Err(error) = dump(head, true) {
                assert!(error.offset as usize <= end, "{head}");
                assert_ne!(error.message, "");
            }
        }
    }
}

#[test]
fn explains_why_a_program_is_refused() {
    let message = |source: &str| {
        let error = dump(source, false).unwrap_err();
        (error.offset, error.message)
    };
    let unsupported = "unicode escapes outside of literals and comments are not supported";
    assert_eq!(
        message("class A { int \\u0061; }"),
        (14, unsupported.to_owned())
    );
    assert_eq!(
        message("class A { int a\u{200b}b; }"),
        (
            15,
            "invisible characters in names are not supported".to_owned()
        )
    );
    assert_eq!(
        message("class A { int a = 09; }").0,
        18,
        "{:?}",
        message("class A { int a = 09; }")
    );
    assert_eq!(message("interface A { int a; }").0, 19);
}
