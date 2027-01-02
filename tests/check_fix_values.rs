use std::path::Path;
use std::process::Command;

#[path = "support/work.rs"]
mod work;

const MOST_SECONDS: u64 = 60;

fn fixed(name: &str, text: &str) -> (String, String) {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join(name);
    std::fs::write(&path, text).unwrap();
    std::fs::write(
        dir.path().join("rasp.toml"),
        "[rules]\nno-smart-quotes = \"warn\"\n",
    )
    .unwrap();
    let out = check(dir.path());
    (std::fs::read_to_string(&path).unwrap(), out)
}

fn check(dir: &Path) -> String {
    let out = work::output(
        MOST_SECONDS,
        Command::new(env!("CARGO_BIN_EXE_rasp"))
            .args(["check", "--fix", "--format", "compact"])
            .current_dir(dir)
            .env("NO_COLOR", "1")
            .env("RASP_NO_CACHE", "1")
            .env_remove("GITHUB_ACTIONS"),
    );
    String::from_utf8_lossy(&out.stdout).into_owned()
}

#[test]
fn values_a_program_reads_are_reported_and_kept() {
    for (name, text, rule) in [
        ("a.py", "NOW = \"at \u{2014} now\"\n", "no-em-dash"),
        (
            "b.py",
            "x = y.replace(\"\u{200B}\", \"\")\n",
            "invisible-unicode",
        ),
        (
            "c.py",
            "title = \"\u{201C}quoted\u{201D}\"\n",
            "no-smart-quotes",
        ),
        ("d.ts", "const cut = /a \u{2014} (b)/;\n", "no-em-dash"),
        (
            "e.tsx",
            "const a = <td>{b ?? \"\u{2014}\"}</td>;\n",
            "no-em-dash",
        ),
        (
            "f.yml",
            "names: [north \u{2014} south, east]\n",
            "no-em-dash",
        ),
        ("g.json", "{ \"a\": \"\u{200B}\" }\n", "invisible-unicode"),
        ("h.toml", "a = \"x \u{2014} y\"\n", "no-em-dash"),
        ("i.csv", "1,north \u{2014} south\n", "no-em-dash"),
        (
            "j.html",
            "<option value=\"a \u{2014} b\">a</option>\n",
            "no-em-dash",
        ),
        (
            "l.ts",
            "/** ends with `*\u{200B}/` here */\n",
            "invisible-unicode",
        ),
        ("m.c", "// a \\\u{200B}\nint x;\n", "invisible-unicode"),
        ("n.js", "const a\u{200D}b = 1;\n", "invisible-unicode"),
        ("o.swift", "let a\u{200B}b = 1\n", "invisible-unicode"),
        ("p.sh", "rm a\u{200B}b\n", "invisible-unicode"),
        ("q.css", ".a\u{200B}b { top: 0 }\n", "invisible-unicode"),
        (
            "r.md",
            "Ping @\u{200B}ada and `a\u{200B}b`.\n",
            "invisible-unicode",
        ),
        (
            "s.tsx",
            "const a = <p>\u{201C}Hi\u{201D} it\u{2019}s</p>;\n",
            "no-smart-quotes",
        ),
        (
            "t.tsx",
            "const a = <p>see // one \u{2014} two</p>;\n",
            "no-em-dash",
        ),
        (
            "u.js",
            "// @flow\nconst a = (b: any) => <p>it\u{2019}s {(b: string)}</p>;\n",
            "no-smart-quotes",
        ),
        (
            "v.vue",
            "<template><p>it\u{2019}s</p></template>\n",
            "no-smart-quotes",
        ),
        ("w.sh", "echo \u{201C}a b\u{201D}\n", "no-smart-quotes"),
        ("x.html", "<p>it\u{2019}s</p>\n", "no-smart-quotes"),
        (
            "y.kt",
            "val a = \"${f(\"http://a \u{2014} b\")}\"\n",
            "no-em-dash",
        ),
        (
            "z.py",
            "a = f\"{d[\"\u{201C}q\u{201D}\"]}\"\n",
            "no-smart-quotes",
        ),
        ("z.rb", "a = b =~ /# one \u{2014} two/\n", "no-em-dash"),
        ("z.scss", "a { b: url(//c/d \u{2014} e) }\n", "no-em-dash"),
        (
            "z.md",
            "a <b title=\"one \u{2014} two\">c</b>\n",
            "no-em-dash",
        ),
        ("k.sh", "echo a \u{2014} b\n", "no-em-dash"),
    ] {
        let (after, out) = fixed(name, text);
        assert_eq!(after, text, "{name}");
        assert!(out.contains(rule), "{name}: {out}");
    }
}

#[test]
fn text_in_a_yaml_block_is_a_value() {
    let text = "a:\n  - run: |\n      # one \u{2014} two\n\n      log(`#${n}: a \u{2014} b`)\n    b: >- # c\n      x # one \u{2014} two\n";
    let (after, out) = fixed("a.yml", text);
    assert_eq!(after, text, "{out}");
    let (after, _) = fixed(
        "a.yml",
        "a: |\n  x\n# one \u{2014} two\nb: 1 # c \u{2014} d\n",
    );
    assert_eq!(after, "a: |\n  x\n# one, two\nb: 1 # c, d\n");
    let (after, _) = fixed(
        "a.yml",
        "- run: |\n    x\n  # one \u{2014} two\n  b: 1\n- |\n # c \u{2014} d\n",
    );
    assert_eq!(
        after,
        "- run: |\n    x\n  # one, two\n  b: 1\n- |\n # c \u{2014} d\n"
    );
}

#[test]
fn code_links_and_lone_dashes_in_prose_are_kept() {
    for text in [
        "| a | \u{2014} | b |\n",
        "\u{2014} Ada\n",
        "Use `a \u{2014} b` here.\n",
        "See [the notes](notes\u{2014}today.md) and [[Plan \u{2014} May]].\n",
        "```python\nx = \"a \u{2014} b\"\n```\n",
    ] {
        let (after, out) = fixed("a.md", text);
        assert_eq!(after, text, "{out}");
        assert!(out.contains("no-em-dash"), "{out}");
    }
}

#[test]
fn prose_comments_and_stray_characters_in_code_are_fixed() {
    for (name, before, after) in [
        ("a.md", "Fast \u{2014} and small.\n", "Fast, and small.\n"),
        ("a.md", "End\u{2014}here.\n", "End, here.\n"),
        (
            "a.md",
            "**Fast** \u{2014} [small](b.md).\n",
            "**Fast**, [small](b.md).\n",
        ),
        ("a.rst", "Fast \u{2014} and small.\n", "Fast, and small.\n"),
        (
            "a.py",
            "x = 1  # fast \u{2014} small\n",
            "x = 1  # fast, small\n",
        ),
        (
            "a.yml",
            "# fast \u{2014} small\na: 1\n",
            "# fast, small\na: 1\n",
        ),
        ("a.ts", "const z\u{200B} = 1;\n", "const z = 1;\n"),
        ("a.ts", "// one\u{200B}two\n", "// onetwo\n"),
        (
            "a.vue",
            "<script>\nconst z\u{200B} = \u{201C}a\u{201D};\n</script>\n",
            "<script>\nconst z = \"a\";\n</script>\n",
        ),
        (
            "a.tsx",
            "const a = <p>\n  one  \n  {/* two \u{2014} three */}\n</p>;\n",
            "const a = <p>\n  one\n  {/* two, three */}\n</p>;\n",
        ),
        (
            "a.ts",
            "const s = \u{201C}hello\u{201D};\n",
            "const s = \"hello\";\n",
        ),
    ] {
        assert_eq!(fixed(name, before).0, after, "{name}");
    }
}

#[test]
fn many_findings_on_one_long_line_are_fixed_in_linear_time() {
    let words = 20_000;
    let (text, _) = fixed(
        "a.js",
        &format!("/* {}*/\n", "word \u{2014} word ".repeat(words)),
    );
    assert_eq!(text, format!("/* {}*/\n", "word, word ".repeat(words)));
}

#[test]
fn a_dash_that_a_comma_would_break_is_kept() {
    for text in [
        "First, \u{2014} then the next.\n",
        "First \u{2014}, then the next.\n",
        "**Note:** \u{2014} then the next.\n",
        "It is done. \u{2014} And the next.\n",
        "One of these \u{2014} \u{2014} and the next.\n",
        "It is (the first \u{2014}) and the next.\n",
        "La mesa \u{2014} una tabla con patas \u{2014} est\u{e1} en la casa.\n",
        "\u{41c}\u{43e}\u{441}\u{43a}\u{432}\u{430} \u{2014} \u{441}\u{442}\u{43e}\u{43b}\u{438}\u{446}\u{430}.\n",
    ] {
        let (after, out) = fixed("a.md", text);
        assert_eq!(after, text);
        assert!(out.contains("no-em-dash"), "{text}: {out}");
    }
    let text = "El nombre de la cosa \u{2014} una palabra.\n\nThe name of it \u{2014} a word.\n";
    let (after, _) = fixed("b.md", text);
    assert_eq!(
        after,
        "El nombre de la cosa \u{2014} una palabra.\n\nThe name of it, a word.\n"
    );
}
