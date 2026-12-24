use std::fmt::Write as _;
use std::path::Path;
use std::process::Command;

const FILES_PER_LANGUAGE: usize = 60;
const RULES: &str = "[rules]\nno-smart-quotes = \"warn\"\nsecrets = \"off\"\n";

struct Value {
    open: &'static str,
    close: &'static str,
    without: &'static [&'static str],
}

const fn value(open: &'static str, close: &'static str, without: &'static [&'static str]) -> Value {
    Value {
        open,
        close,
        without,
    }
}

struct Language {
    name: &'static str,
    head: &'static str,
    tail: &'static str,
    comment: (&'static str, &'static str),
    code: &'static [&'static str],
    values: &'static [Value],
    may_keep_all: bool,
}

const ATOMS: &[&str] = &[
    "x",
    "it's",
    "\"",
    "'",
    "`",
    " # y",
    " // y",
    "/* y",
    "*/",
    "-- y",
    "<!-- y",
    "<<EOF",
    "EOF",
    "<<~A",
    "$$",
    "(",
    ")",
    "{",
    "}",
    "[",
    "]",
    "%w[",
    "/",
    "\u{2014} z",
    "a \u{2014} b",
    "\u{201c}q\u{201d}",
    "a\u{200b}b",
    "é",
    "日本",
    "  ",
    "\t",
    "  \n",
    "\n",
    "\t\n",
    "\n\n",
    "  \n  \n",
    "1<<2",
    "\\\\",
    "#{",
    "${",
    "=begin",
    "---",
    "|",
    ">",
    ":",
    ", ",
];

const DOUBLE: &[&str] = &["\"", "\\", "{", "}", "$", "`", "("];
const SINGLE: &[&str] = &["'", "\\"];
const ONE_LINE: &[&str] = &["\"", "\\", "\n", "{", "}", "$", "`", "("];

const LANGUAGES: &[Language] = &[
    Language {
        name: "a.sh",
        head: "",
        tail: "",
        comment: ("# ", ""),
        code: &[
            "echo a",
            "x=$((1<<n))",
            "((x=1<<2))",
            "echo ${#a} ${a#b}",
            "a=\"$(case b in b) c ;; esac)\"",
        ],
        values: &[
            value("cat <<'E1'\n", "\nE1\n", &[]),
            value("cat <<!\n", "\n!\n", &["$", "`", "\\"]),
            value("cat <<-\"E 2\" | sort\n", "\nE 2\n", &[]),
            value("a='", "'\n", SINGLE),
            value("a=\"", "\"\n", DOUBLE),
            value("a=\"${b:-\"", "\"}\"\n", DOUBLE),
            value("a=\"`echo \"", "\"`\"\n", DOUBLE),
            value("a=\"$(echo '", "')\"\n", SINGLE),
        ],
        may_keep_all: false,
    },
    Language {
        name: "a.rb",
        head: "",
        tail: "",
        comment: ("# ", ""),
        code: &[
            "a = b / 2",
            "a.gsub(/[\"'#]/, '')",
            "a = ?\"",
            "a = %w[b c]",
            "a = b ? c : d",
            "a = $'",
        ],
        values: &[
            value("a = <<~'E1'\n", "\nE1\n", &[]),
            value("a = <<-E1.strip\n", "\n  E1\n", &["#{", "\\"]),
            value("a = '", "'\n", SINGLE),
            value("a = \"", "\"\n", DOUBLE),
            value("a = %q(", ")\n", &["(", ")", "\\"]),
            value("a = %Q[", "]\n", &["[", "]", "\\", "#{"]),
        ],
        may_keep_all: false,
    },
    Language {
        name: "a.py",
        head: "",
        tail: "",
        comment: ("# ", ""),
        code: &[
            "a = 1",
            "a = {'b': \"c\"}",
            "a = f\"{b['c']}\"",
            "a = b[\"'\"]",
        ],
        values: &[
            value("a = \"\"\"", "\"\"\"\n", &["\"", "\\"]),
            value("a = r'''", "'''\n", &["'", "\\"]),
            value("a = \"", "\"\n", ONE_LINE),
            value(
                "a = f\"\"\"b{\"\"\"",
                "\"\"\"}c\"\"\"\n",
                &["\"", "\\", "{", "}"],
            ),
            value("a = f\"{\"", "\"}\"\n", ONE_LINE),
        ],
        may_keep_all: false,
    },
    Language {
        name: "a.js",
        head: "",
        tail: "",
        comment: ("// ", ""),
        code: &[
            "a = b / 2;",
            "a = /[/'\"`]/;",
            "a = b ? `${c}` : 'd';",
            "a = 1; /* b */",
        ],
        values: &[
            value("a = `", "`;\n", &["`", "\\", "${"]),
            value("a = `${b(`", "`)}`;\n", &["`", "\\", "${"]),
            value("a = \"", "\";\n", ONE_LINE),
            value("a = '", "';\n", &["'", "\\", "\n"]),
        ],
        may_keep_all: false,
    },
    Language {
        name: "a.go",
        head: "package a\n",
        tail: "",
        comment: ("// ", ""),
        code: &["var _ = 'a'", "var _ = '\"'", "var _ = 1 << 2"],
        values: &[
            value("var _ = `", "`\n", &["`"]),
            value("var _ = \"", "\"\n", ONE_LINE),
        ],
        may_keep_all: false,
    },
    Language {
        name: "a.rs",
        head: "",
        tail: "",
        comment: ("// ", ""),
        code: &[
            "const A: char = '\"';",
            "fn a<'b>(c: &'b str) {}",
            "/* a /* b */ */",
        ],
        values: &[
            value("const A: &str = r#\"", "\"#;\n", &["\"", "#"]),
            value("const A: &str = \"", "\";\n", &["\"", "\\"]),
        ],
        may_keep_all: false,
    },
    Language {
        name: "a.kt",
        head: "",
        tail: "",
        comment: ("// ", ""),
        code: &["val a = '\"'", "val a = \"${b[\"c\"]}\"", "val a = b / 2"],
        values: &[
            value("val a = \"\"\"", "\"\"\"\n", &["\"", "${"]),
            value("val a = \"${b(\"\"\"", "\"\"\")}\"\n", &["\"", "${"]),
            value("val a = \"", "\"\n", ONE_LINE),
        ],
        may_keep_all: false,
    },
    Language {
        name: "a.swift",
        head: "",
        tail: "",
        comment: ("// ", ""),
        code: &[
            "let a = #\"\\\"#",
            "let a = \"\\(b[\"c\"])\"",
            "let a = b / 2",
        ],
        values: &[
            value("let a = \"\"\"\n", "\n\"\"\"\n", &["\"", "\\"]),
            value("let a = #\"\"\"\n", "\n\"\"\"#\n", &["\"", "#"]),
            value("let a = \"", "\"\n", ONE_LINE),
        ],
        may_keep_all: false,
    },
    Language {
        name: "a.cpp",
        head: "",
        tail: "",
        comment: ("// ", ""),
        code: &[
            "auto a = 1'000;",
            "auto a = L'\"';",
            "auto a = '\\'';",
            "/* a */",
        ],
        values: &[
            value("auto a = R\"x(", ")x\";\n", &[]),
            value("auto a = \"", "\";\n", ONE_LINE),
        ],
        may_keep_all: false,
    },
    Language {
        name: "a.cs",
        head: "",
        tail: "",
        comment: ("// ", ""),
        code: &[
            "var a = '\"';",
            "var a = $\"{b[\"c\"]}\";",
            "var a = @\"\\\";",
        ],
        values: &[
            value("var a = @\"", "\";\n", &["\""]),
            value("var a = \"\"\"\n", "\n\"\"\";\n", &["\""]),
            value("var a = \"", "\";\n", ONE_LINE),
        ],
        may_keep_all: false,
    },
    Language {
        name: "a.php",
        head: "<p>it's</p>\n<?php\n",
        tail: "",
        comment: ("// ", ""),
        code: &["$a = 1 / 2;", "$a = \"{$b['c']}\";", "#[A]", "/* a */"],
        values: &[
            value("$a = <<<'E1'\n", "\nE1;\n", &[]),
            value("$a = '", "';\n", SINGLE),
            value("$a = \"", "\";\n", DOUBLE),
        ],
        may_keep_all: false,
    },
    Language {
        name: "a.sql",
        head: "",
        tail: "",
        comment: ("-- ", ""),
        code: &["select 1;", "select a / 2;", "/* a */"],
        values: &[
            value("select '", "';\n", SINGLE),
            value("select $a$", "$a$;\n", &["$"]),
        ],
        may_keep_all: false,
    },
    Language {
        name: "a.yaml",
        head: "",
        tail: "",
        comment: ("# ", ""),
        code: &["a: it's", "b: [1, 'c']", "- \"d\": e"],
        values: &[value("a: \"", "\"\n", &["\"", "\\", "\n"])],
        may_keep_all: false,
    },
    Language {
        name: "a.lua",
        head: "",
        tail: "",
        comment: ("-- ", ""),
        code: &["a = b / 2", "a = '\"'"],
        values: &[
            value("a = [[", "]]\n", &["]", "["]),
            value("a = [==[", "]==]\n", &["]"]),
            value("a = \"", "\"\n", ONE_LINE),
        ],
        may_keep_all: true,
    },
    Language {
        name: "a.dart",
        head: "",
        tail: "",
        comment: ("// ", ""),
        code: &["var a = '${b['c']}';", "var a = b / 2;"],
        values: &[
            value("var a = '''", "''';\n", &["'", "\\", "${"]),
            value("var a = r\"\"\"", "\"\"\";\n", &["\""]),
        ],
        may_keep_all: true,
    },
    Language {
        name: "a.gradle",
        head: "",
        tail: "",
        comment: ("// ", ""),
        code: &["a = b + 2", "a = \"${b[\"c\"]}\""],
        values: &[
            value("a = b /2; c = '''", "'''\n", &["'", "\\"]),
            value("a = ~/[\"']/; c = '''", "'''\n", &["'", "\\"]),
            value("a = '''", "'''\n", &["'", "\\"]),
            value("a = \"\"\"", "\"\"\"\n", &["\"", "\\", "${"]),
        ],
        may_keep_all: true,
    },
    Language {
        name: "a.ex",
        head: "",
        tail: "",
        comment: ("# ", ""),
        code: &["a = 1", "a = \"#{b[\"c\"]}\""],
        values: &[
            value("a = [?\", \"\"\"\n", "\n\"\"\"]\n", &["\"", "\\", "#{"]),
            value("a = ~S\"\"\"\n", "\n\"\"\"\n", &["\"", "\\"]),
            value("a = \"\"\"\n", "\n\"\"\"\n", &["\"", "\\", "#{"]),
            value("a = \"", "\"\n", DOUBLE),
        ],
        may_keep_all: true,
    },
    Language {
        name: "a.erl",
        head: "",
        tail: "",
        comment: ("% ", ""),
        code: &["a() -> 1.", "a() -> 'b'."],
        values: &[
            value("a() -> [$\", \"", "\"].\n", DOUBLE),
            value("a() -> \"", "\".\n", DOUBLE),
        ],
        may_keep_all: true,
    },
    Language {
        name: "a.scala",
        head: "",
        tail: "",
        comment: ("// ", ""),
        code: &["val a = b / 2", "val a = \"${b}\"", "val a = b.c('d')"],
        values: &[
            value("val a = \"\"\"", "\"\"\"\n", &["\"", "${"]),
            value(
                "val a = b.split('\"'); val c = \"\"\"",
                "\"\"\"\n",
                &["\"", "${"],
            ),
            value("val a = \"", "\"\n", ONE_LINE),
        ],
        may_keep_all: true,
    },
    Language {
        name: "a.nim",
        head: "",
        tail: "",
        comment: ("# ", ""),
        code: &["let a = b div 2", "let a = 'b'"],
        values: &[
            value("let a = \"\"\"", "\"\"\"\n", &["\""]),
            value("let a = '\"'; let b = \"\"\"", "\"\"\"\n", &["\""]),
            value("let a = \"", "\"\n", ONE_LINE),
        ],
        may_keep_all: true,
    },
    Language {
        name: "a.jl",
        head: "",
        tail: "",
        comment: ("# ", ""),
        code: &["a = b'", "a = \"$(b)\""],
        values: &[
            value("a = \"\"\"", "\"\"\"\n", &["\"", "\\", "$"]),
            value("a = raw\"\"\"", "\"\"\"\n", &["\"", "\\"]),
            value("a = \"", "\"\n", DOUBLE),
        ],
        may_keep_all: true,
    },
    Language {
        name: "a.hs",
        head: "",
        tail: "",
        comment: ("-- ", ""),
        code: &["a = b' 'c'", "a = \"b\"", "a = (<>) b"],
        values: &[
            value("a = \"", "\"\n", ONE_LINE),
            value("a = b --> \"", "\"\n", ONE_LINE),
            value("a = [r|", "|]\n", &["|", "]"]),
        ],
        may_keep_all: true,
    },
    Language {
        name: "a.r",
        head: "",
        tail: "",
        comment: ("# ", ""),
        code: &["a <- b %in% c", "a <- 'b'"],
        values: &[
            value("a <- \"", "\"\n", &["\"", "\\"]),
            value("a <- '", "'\n", SINGLE),
            value("a <- r\"{", "}\"\n", &["}"]),
        ],
        may_keep_all: true,
    },
    Language {
        name: "a.cmake",
        head: "",
        tail: "",
        comment: ("# ", ""),
        code: &["set(a b)", "set(a \"${b}\")"],
        values: &[
            value("set(a \"", "\")\n", &["\"", "\\", "$"]),
            value("set(a [===[", "]===])\n", &["]"]),
        ],
        may_keep_all: true,
    },
    Language {
        name: "a.graphql",
        head: "",
        tail: "",
        comment: ("# ", ""),
        code: &["type A { b: Int }"],
        values: &[value("\"\"\"", "\"\"\"\nscalar B\n", &["\"", "\\"])],
        may_keep_all: true,
    },
    Language {
        name: "a.clj",
        head: "",
        tail: "",
        comment: ("; ", ""),
        code: &["(def a \\\")", "(def a \"b\")"],
        values: &[
            value("(def a \"", "\")\n", &["\"", "\\"]),
            value("(def a \\; \"", "\")\n", &["\"", "\\"]),
        ],
        may_keep_all: true,
    },
    Language {
        name: "a.ini",
        head: "[a]\n",
        tail: "",
        comment: ("; ", ""),
        code: &["a = b"],
        values: &[
            value("a = b;", ".\n", &["\n"]),
            value("a = \"", "\"\n", &["\"", "\\"]),
        ],
        may_keep_all: true,
    },
    Language {
        name: "a.fish",
        head: "",
        tail: "",
        comment: ("# ", ""),
        code: &["set a b", "echo a#b"],
        values: &[
            value("set a '", "'\n", SINGLE),
            value("set a \"", "\"\n", DOUBLE),
        ],
        may_keep_all: true,
    },
    Language {
        name: "justfile",
        head: "",
        tail: "",
        comment: ("# ", ""),
        code: &["a := 'b'"],
        values: &[
            value("a := '''", "'''\n", &["'"]),
            value("a := \"\"\"", "\"\"\"\n", &["\"", "\\"]),
        ],
        may_keep_all: true,
    },
    Language {
        name: "a.ps1",
        head: "",
        tail: "",
        comment: ("# ", ""),
        code: &["$a = 1", "$a = \"$(b)\""],
        values: &[
            value("$a = @'\n", "\n'@\n", &["'"]),
            value("$a = '", "'\n", &["'"]),
            value("$a = @\"\n", "\n\"@\n", &["\"", "$", "`"]),
        ],
        may_keep_all: true,
    },
    Language {
        name: "a.tf",
        head: "",
        tail: "",
        comment: ("# ", ""),
        code: &["a = 1", "a = \"${b}\""],
        values: &[
            value("a = <<-E1\n", "\nE1\n", &["${", "%{"]),
            value("a = \"", "\"\n", ONE_LINE),
        ],
        may_keep_all: false,
    },
    Language {
        name: "a.toml",
        head: "",
        tail: "",
        comment: ("# ", ""),
        code: &["a = 1", "a = 'b\"'"],
        values: &[
            value("a = \"\"\"", "\"\"\"\n", &["\"", "\\"]),
            value("a = '''", "'''\n", &["'"]),
        ],
        may_keep_all: false,
    },
    Language {
        name: "Dockerfile",
        head: "",
        tail: "",
        comment: ("# ", ""),
        code: &["RUN a", "RUN echo it's"],
        values: &[
            value("RUN cat <<'E1'\n", "\nE1\n", &[]),
            value("ENV a b # ", ".\n", &["\n", "\\", "<<", "${"]),
        ],
        may_keep_all: false,
    },
    Language {
        name: "Makefile",
        head: "",
        tail: "",
        comment: ("# ", ""),
        code: &["a: b", "\t@c"],
        values: &[
            value("define a\n", "\nendef\n", &["endef"]),
            value("a = b", ".\n", &["\n", "#", "\\"]),
        ],
        may_keep_all: false,
    },
    Language {
        name: "a.html",
        head: "",
        tail: "",
        comment: ("<!-- ", " -->"),
        code: &["<p>it's</p>", "<br/>", "<script>a = 1;</script>"],
        values: &[
            value("<pre>", "</pre>\n", &["<"]),
            value("<p title='", "'></p>\n", &["'"]),
            value("<script>a = `", "`;</script>\n", &["`", "\\", "${", "<"]),
        ],
        may_keep_all: false,
    },
    Language {
        name: "a.xml",
        head: "<a>\n",
        tail: "</a>\n",
        comment: ("<!-- ", " -->"),
        code: &["<b/>", "<c d=\"e\"/>"],
        values: &[
            value("<b>x", "x</b>\n", &["<"]),
            value("<b c=\"", "\"/>\n", &["\"", "<"]),
            value("<![CDATA[", "]]>\n", &["]"]),
        ],
        may_keep_all: false,
    },
    Language {
        name: "a.properties",
        head: "",
        tail: "",
        comment: ("# ", ""),
        code: &["a=b"],
        values: &[value("a=", "\n", &[])],
        may_keep_all: false,
    },
    Language {
        name: "testdata/a.py",
        head: "",
        tail: "",
        comment: ("# ", ""),
        code: &["a = 1"],
        values: &[value("", "\n", &[])],
        may_keep_all: false,
    },
];

struct Dice(u64);

impl Dice {
    fn roll(&mut self, sides: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        usize::try_from(self.0 % u64::try_from(sides).unwrap()).unwrap()
    }

    fn pick<T>(&mut self, from: &'static [T]) -> &'static T {
        &from[self.roll(from.len())]
    }
}

#[derive(Clone)]
enum Part {
    Comment(String),
    Code(String),
    Value(String),
}

impl Part {
    fn text(&self) -> &str {
        match self {
            Self::Comment(text) | Self::Code(text) | Self::Value(text) => text,
        }
    }
}

fn part(language: &Language, dice: &mut Dice) -> Part {
    let spaces = *dice.pick(&["", "", "  ", "\t"]);
    match dice.roll(5) {
        0 => Part::Code(format!("{}{spaces}\n", dice.pick(language.code))),
        1 => {
            let (open, close) = language.comment;
            let text = dice.pick(&["it's \" one", "one \u{2014} two", "a\u{200b}b", "` {"]);
            Part::Comment(format!("{open}{text}{close}{spaces}\n"))
        }
        _ => {
            let value = dice.pick(language.values);
            let mut payload = String::new();
            for _ in 0..=dice.roll(7) {
                let before = payload.len();
                payload.push_str(dice.pick(ATOMS));
                if value.without.iter().any(|bad| payload.contains(bad)) {
                    payload.truncate(before);
                }
            }
            Part::Value(format!("{}{payload}{}", value.open, value.close))
        }
    }
}

fn joined(language: &Language, parts: &[Part]) -> String {
    let mut text = language.head.to_owned();
    for part in parts {
        text.push_str(part.text());
    }
    text + language.tail
}

fn fix(dir: &Path) -> String {
    let out = Command::new(env!("CARGO_BIN_EXE_rasp"))
        .args(["check", "--fix", "--format", "json"])
        .current_dir(dir)
        .env("NO_COLOR", "1")
        .env("RASP_NO_CACHE", "1")
        .env_remove("GITHUB_ACTIONS")
        .output()
        .unwrap();
    assert!(
        matches!(out.status.code(), Some(0 | 1)),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8(out.stdout).unwrap()
}

fn write(path: &Path, text: &str) {
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, text).unwrap();
}

fn problem(language: &Language, parts: &[Part], after: &str) -> Option<String> {
    let holds_a_value = parts.iter().any(|part| matches!(part, Part::Value(_)));
    if language.may_keep_all && holds_a_value && after == joined(language, parts) {
        return None;
    }
    let mut rest = after.strip_prefix(language.head)?;
    let is_recorded = language.name.contains('/');
    let mut may_keep = false;
    for part in parts {
        let text = part.text();
        may_keep |= language.may_keep_all && matches!(part, Part::Value(_));
        let expected = match part {
            Part::Value(_) => text.to_owned(),
            _ if is_recorded || language.name.ends_with(".properties") => text.to_owned(),
            Part::Code(_) => format!("{}\n", text.trim_end()),
            Part::Comment(_) => format!(
                "{}\n",
                text.trim_end()
                    .replace(" \u{2014} ", ", ")
                    .replace('\u{200b}', "")
            ),
        };
        let kept = || rest.strip_prefix(text).filter(|_| may_keep);
        let Some(next) = rest.strip_prefix(&expected).or_else(kept) else {
            let found: String = rest.chars().take(expected.chars().count() + 20).collect();
            return Some(format!("expected {expected:?}\nfound    {found:?}"));
        };
        rest = next;
    }
    (rest != language.tail).then(|| format!("left over: {rest:?}"))
}

fn still_wrong(language: &Language, parts: &[Part]) -> Option<String> {
    let dir = tempfile::tempdir().unwrap();
    write(&dir.path().join("rasp.toml"), RULES);
    let path = dir.path().join(language.name);
    write(&path, &joined(language, parts));
    drop(fix(dir.path()));
    problem(language, parts, &std::fs::read_to_string(path).unwrap())
}

fn smallest(language: &Language, mut parts: Vec<Part>) -> (String, String) {
    let mut why = still_wrong(language, &parts).unwrap_or_default();
    let mut index = 0;
    while index < parts.len() {
        let mut fewer = parts.clone();
        drop(fewer.remove(index));
        if let Some(reason) = still_wrong(language, &fewer) {
            parts = fewer;
            why = reason;
        } else {
            index += 1;
        }
    }
    (joined(language, &parts), why)
}

#[test]
fn hostile_files_keep_every_value_and_lose_every_stray_space() {
    let seed = std::env::var("RASP_FUZZ_SEED")
        .ok()
        .and_then(|seed| seed.parse().ok())
        .unwrap_or(0x5eed);
    let mut dice = Dice(seed);
    let dir = tempfile::tempdir().unwrap();
    write(&dir.path().join("rasp.toml"), RULES);
    let mut cases = Vec::new();
    for language in LANGUAGES {
        for number in 0..FILES_PER_LANGUAGE {
            let parts: Vec<Part> = (0..=dice.roll(6))
                .map(|_| part(language, &mut dice))
                .chain([Part::Code(format!("{}\n", language.code[0]))])
                .collect();
            let path = dir.path().join(format!("{number}")).join(language.name);
            write(&path, &joined(language, &parts));
            cases.push((language, parts, path));
        }
    }
    drop(fix(dir.path()));
    let mut report = String::new();
    let mut failed = 0;
    for (language, parts, path) in &cases {
        let after = std::fs::read_to_string(path).unwrap();
        if problem(language, parts, &after).is_some() {
            failed += 1;
            if failed <= 12 {
                let (text, why) = smallest(language, parts.clone());
                writeln!(report, "{}: {text:?}\n{why}\n", language.name).unwrap();
            }
        }
    }
    assert_eq!(failed, 0, "of {} files:\n{report}", cases.len());
    let again = fix(dir.path());
    let again: serde_json::Value = serde_json::from_str(&again).unwrap();
    assert_eq!(again["summary"]["fixesApplied"], 0, "{again}");
    assert_eq!(again["summary"]["fixable"], 0, "{again}");
}
