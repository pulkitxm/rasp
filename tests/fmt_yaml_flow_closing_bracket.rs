#![cfg(feature = "js")]

#[path = "support/prettier.rs"]
mod prettier;

use std::path::PathBuf;

use prettier::{assert_matches_prettier, format_stdin, official};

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
        let rasp = format_stdin(&rasp, &["fmt"], "flow.yaml", text);
        assert_eq!(rasp.status.code(), Some(2), "rasp accepts {text}");
    }
    let Some(prettier) = official("RASP_PARITY_PRETTIER", "prettier") else {
        return;
    };
    for text in REJECTED {
        let prettier = format_stdin(&prettier, &[], "flow.yaml", text);
        assert_ne!(prettier.status.code(), Some(0), "prettier accepts {text}");
    }
}
