use std::path::Path;

use proptest::prelude::*;
use typos::tokens::{Tokenizer, TokenizerBuilder};

use super::identifiers;

type Found = Vec<(usize, String)>;

fn both(tokenizer: &Tokenizer, content: &[u8]) -> (Found, Found) {
    let ours = identifiers(tokenizer, content)
        .map(|found| (found.offset(), found.token().to_owned()))
        .collect();
    let theirs = tokenizer
        .parse_bytes(content)
        .map(|found| (found.offset(), found.token().to_owned()))
        .collect();
    (ours, theirs)
}

fn assert_same(content: &[u8]) {
    let (ours, theirs) = both(&Tokenizer::new(), content);
    assert_eq!(ours, theirs, "{:?}", String::from_utf8_lossy(content));
}

const PIECES: &[&str] = &[
    "a",
    "f",
    "F",
    "e",
    "g",
    "Z",
    "0",
    "0x",
    "0X",
    "7",
    "12",
    "word",
    "camelCase",
    "SCREAMING",
    "ey",
    "st",
    "nd",
    "rd",
    "th",
    "1st",
    "_",
    "__",
    "'",
    "-",
    ".",
    "+",
    "/",
    "//",
    "://",
    "http://",
    "a.b/",
    "@",
    ":",
    ":80",
    "=",
    "==",
    "===",
    "#",
    "#fff",
    "#FFAA00",
    "%",
    "%s",
    "\\",
    "\\n",
    "\\\\",
    " ",
    "\n",
    "\r\n",
    "\t",
    "\"",
    "(",
    ")",
    "{",
    "}",
    "[",
    "]",
    "?",
    "!",
    "$",
    "&",
    "*",
    ",",
    ";",
    "~",
    "`",
    "|",
    "^",
    "<",
    ">",
    "\u{0}",
    "\u{7f}",
    "\u{feff}",
    "\u{e9}",
    "\u{e9}t",
    "\u{2028}",
    "\u{1f600}",
    "\u{4f60}\u{597d}",
    "\u{300}",
    "\u{b7}",
    "\u{37a}",
    "\u{ff3f}",
    "00000000-0000-4000-a000-00000000000",
    "0123456789abcdef0123456789abcdef",
    "0123456789ABCDEF0123456789ABCDEF",
    "abcdefghijklmnopqrstu",
    "AAAAC3NzaC1lZDI1NTE5AAAAI",
    "abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQ",
];

#[test]
fn literals_are_left_out_as_typos_does() {
    let long = |text: &str, count: usize| text.repeat(count);
    let mut texts: Vec<String> = [
        "",
        "hello world",
        "2621d6e5-1c5d-4b7f-9a53-abcdefabcdef x 2621D6E5-1C5D-4B7F-9A53-ABCDEFABCDEF",
        "2621d6e5-1c5d-4b7f-9a53-abcdefabcdefg",
        "mail me@example.com or me@example.com_x or a:b@c",
        "https://user:pass@example.com:8080/path?query=1#part_x http://nope example.com:/x",
        "eyJhbGciOiJIUzI1NiIsInR5cCI6IkpXVCJ9.eyJzdWIiOiIxMjM0NTY3ODkwIiwibmFtZSI6.SflKxwRJSMeKKF2QT4fwpMeJf36POk6yJV",
        "ssh-ed25519 AAAAC3NzaC1lZDI1NTE5AAAAI0123456789012345678901234567890123456789012 me",
        "aGVsbG8gd29ybGQ= aGVsbG8gd29ybA== a/b+ abc= ab=",
        "1st 2nd_ __3rd__ 4thing 0xDEAD_BEEFzz 0b1 1'000 12abc _ __a",
        "#fff #FFF; #fffffffff #abcdefg \\nword \\\\\\n %dword %-5d 100% #",
    ]
    .map(str::to_owned)
    .into();
    for count in [511, 512] {
        texts.push(format!("{}@example.com next", long("a-", count)));
        texts.push(format!("{}b@example.com next", long("a-", count)));
    }
    for count in [1022, 1023, 1024, 1025] {
        texts.push(format!("{}@example.com next", long("a", count)));
        texts.push(format!("{}://a/b next", long("a", count)));
        texts.push(format!("http://{}/x next", long("a", count)));
        texts.push(format!("http://a:{}@b/x next", long("p", count)));
        texts.push(format!("http://a:{}/x next", long("1", count)));
        texts.push(format!("{}n next", long("\\", count)));
    }
    for count in 86..=94 {
        texts.push(format!("{} next", long("k", count)));
        texts.push(format!("{}= next", long("k", count)));
    }
    for text in &texts {
        assert_same(text.as_bytes());
        assert_same(format!("\u{e9} {text}").as_bytes());
        assert_same(format!("{text}\u{e9}").as_bytes());
    }
}

#[test]
fn bytes_that_are_not_text_are_skipped_as_typos_does() {
    for content in [
        &b"one \xff two \xc3 three \xe2\x82 four"[..],
        b"\xe2\x82",
        b"\xffstart",
        b"end\xf0\x9f\x98",
        b"one \xe9 two",
    ] {
        assert_same(content);
        let mut ascii_only = TokenizerBuilder::new();
        let (ours, theirs) = both(&ascii_only.unicode(false).build(), content);
        assert_eq!(ours, theirs, "{content:?}");
    }
}

#[test]
fn the_sources_of_this_repository_read_as_typos_reads_them() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let mut read = 0;
    let folders = ["src", "site/src", "crates/rasp-grep"].map(|name| root.join(name));
    for entry in folders.iter().flat_map(ignore::Walk::new).flatten() {
        if entry
            .file_type()
            .is_some_and(crate::engine::is_regular_file)
            && entry.metadata().is_ok_and(|meta| meta.len() < 60_000)
            && let Ok(content) = std::fs::read(entry.path())
        {
            let (ours, theirs) = both(&Tokenizer::new(), &content);
            assert!(ours == theirs, "{}", entry.path().display());
            read += 1;
        }
    }
    assert!(read > 200, "{read} files");
}

#[test]
fn a_long_run_is_read_once() {
    let short = "a-".repeat(511);
    for (start, part, count, end) in [
        ("", "a-", 200_000, ""),
        ("://", "b", 1_000_000, ""),
        (":", "b", 1_000_000, ""),
        ("://c:", "b", 1_000_000, ""),
        ("://c:d@", "b", 1_000_000, ""),
        ("@", "b", 1_000_000, "\u{e9}"),
    ] {
        let before = if start.is_empty() { "" } else { &short };
        let text = |count| format!("{before}{start}{}{end}", part.repeat(count));
        crate::growth::in_a_straight_line(start, count, text, |text| {
            assert!(identifiers(&Tokenizer::new(), text.as_bytes()).count() > 1);
        });
    }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(4000))]

    #[test]
    fn any_mix_of_pieces_reads_as_typos_reads_it(
        parts in prop::collection::vec(prop::sample::select(PIECES), 0..24)
    ) {
        let (ours, theirs) = both(&Tokenizer::new(), parts.concat().as_bytes());
        prop_assert_eq!(ours, theirs);
    }

    #[test]
    fn any_bytes_read_as_typos_reads_them(content in prop::collection::vec(any::<u8>(), 0..200)) {
        let (ours, theirs) = both(&Tokenizer::new(), &content);
        prop_assert_eq!(ours, theirs);
    }
}
