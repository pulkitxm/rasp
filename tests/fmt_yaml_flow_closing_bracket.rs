#![cfg(feature = "js")]

use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};

const ACCEPTED: &[&str] = &[
"labels: [
  \"a\",
  \"b\"
]
other: 1
",
"x:
  y:
    labels: [
      \"a\",
      'b'
    ]
    m: {
      \"a\": \"b\"
    }
  z: 1
",
"- x: [
    \"a\"
  ]
  y: {
    \"a\": 1
  }
- [
  \"q\"
]
- {
  \"q\": 1
}
",
"x:
  a: [
  ]
  b: {
  }
c: [
]
",
"x:
  a: [
    \"a\", # one
    # two
    \"b\" # three
    # four
  ] # five
  b: 1
",
"x: [
  [\"a\",
  \"b\"
  ],
  {\"c\": \"d\"
  }
]
",
"k: !!seq [
 \"a\"
]
j: &a {
 \"b\": 1
}
i: *a
",
"k:
- \"a\"
- [
  \"a\"
]
l: {
  \"x\": [
    \"y\"
  ]
}
",
"? [
  \"a\"
]
: [
  \"b\"
]
",
"k: [\r
  \"a\"\r
]\r
j: 1\r
",
"a: [
  \"x\"
]
---
b: {
  \"x\": 1
}
...
",
"k:
  [
    \"a\"
  ]
j:
  [
    \"a\"
]
",
"k: [
  \"a\": \"b\",
  ? \"c\"
]
",
"k: [
  \"aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa\", \"bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb\", \"c\"
]
"
];

const REJECTED: &[&str] = &[
    "x:
  y: [
    \"a\"
]
",
    "x:
  y: [
    \"a\"
 ]
",
    "x:
 y: [
  a
]
",
    "x: [
  [\"a\",
  \"b\"
],
  \"c\"
]
",
    "k: [
  \"a\",
\"b\"]
",
    "k: [
  \"a\"
, \"b\"]
",
    "k: [
  \"a\"
}
",
    "k: [
  \"a\"
], x
",
    "k: [
  \"a\"
]
- b
",
    "k: [
  \"a\"
]
  b: 1
",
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

fn format_stdin(program: &Path, prefix: &[&str], name: &str, text: &str) -> Output {
    let dir = tempfile::tempdir().unwrap_or_else(|error| panic!("{error}"));
    let root = dir.path();
    std::fs::create_dir_all(root.join(".git")).unwrap_or_else(|error| panic!("{error}"));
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

fn assert_matches_prettier(name: &str, text: &str) {
    let prettier = prettier();
    let rasp = PathBuf::from(env!("CARGO_BIN_EXE_rasp"));
    let expected = format_stdin(&prettier, &[], name, text);
    assert_eq!(
        expected.status.code(),
        Some(0),
        "prettier refused {name}: {}",
        String::from_utf8_lossy(&expected.stderr)
    );
    let actual = format_stdin(&rasp, &["fmt"], name, text);
    assert_eq!(
        actual.status.code(),
        Some(0),
        "rasp refused {name}: {}",
        String::from_utf8_lossy(&actual.stderr)
    );
    assert_eq!(
        String::from_utf8_lossy(&actual.stdout),
        String::from_utf8_lossy(&expected.stdout)
    );
}

#[test]
fn a_closing_bracket_may_sit_at_the_indentation_of_its_parent() {
    for text in ACCEPTED {
        assert_matches_prettier("flow.yaml", text);
    }
}

#[test]
fn formatting_again_changes_nothing() {
    let rasp = PathBuf::from(env!("CARGO_BIN_EXE_rasp"));
    for text in ACCEPTED {
        let first = format_stdin(&rasp, &["fmt"], "flow.yaml", text);
        assert_eq!(first.status.code(), Some(0), "rasp refused {text}");
        let once = String::from_utf8_lossy(&first.stdout);
        let second = format_stdin(&rasp, &["fmt"], "flow.yaml", &once);
        assert_eq!(second.status.code(), Some(0), "rasp refused {once}");
        assert_eq!(String::from_utf8_lossy(&second.stdout), once);
    }
}

#[test]
fn other_lines_of_a_flow_collection_must_be_indented() {
    let rasp = PathBuf::from(env!("CARGO_BIN_EXE_rasp"));
    for text in REJECTED {
        let prettier = format_stdin(&prettier(), &[], "flow.yaml", text);
        assert_ne!(prettier.status.code(), Some(0), "prettier accepts {text}");
        let rasp = format_stdin(&rasp, &["fmt"], "flow.yaml", text);
        assert_eq!(rasp.status.code(), Some(2), "rasp accepts {text}");
    }
}
