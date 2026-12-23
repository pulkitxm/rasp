use std::path::Path;
use std::process::Command;

fn check_fix(dir: &Path) -> String {
    let out = Command::new(env!("CARGO_BIN_EXE_rasp"))
        .args(["check", "--fix", "--format", "compact"])
        .current_dir(dir)
        .env("NO_COLOR", "1")
        .env("RASP_NO_CACHE", "1")
        .env_remove("GITHUB_ACTIONS")
        .output()
        .unwrap();
    String::from_utf8_lossy(&out.stdout).into_owned()
}

fn changed(cases: &[(&str, &str)]) -> Vec<String> {
    let dir = tempfile::tempdir().unwrap();
    for (number, (name, text)) in cases.iter().enumerate() {
        let path = dir.path().join(number.to_string()).join(name);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text.replace('@', "\u{2014}")).unwrap();
    }
    let out = check_fix(dir.path());
    cases
        .iter()
        .enumerate()
        .filter_map(|(number, (name, text))| {
            let rel = format!("{number}/{name}");
            let after = std::fs::read_to_string(dir.path().join(&rel)).unwrap();
            let is_kept = after == text.replace('@', "\u{2014}");
            let is_reported = out.contains(&rel);
            (!is_kept || !is_reported)
                .then(|| format!("{name}: {text:?}\n became {after:?}, reported: {is_reported}\n"))
        })
        .collect()
}

#[test]
fn values_in_less_common_languages_are_kept_and_reported() {
    let found = changed(&[
        ("setup.cfg", "[metadata]\ndescription = small # one @ two\n"),
        ("a.cfg", "[a]\nb = c; d @ e\n"),
        ("a.ini", "a = \"b ; c @ d\"\n"),
        ("a.ini", "a = \"one  \ntwo\"\n"),
        ("a.ini", "a = 'one  \ntwo'\n"),
        (".gitignore", "foo #bar @ baz\n"),
        (".gitconfig", "x = \"!echo a; echo b @ c\"\n"),
        ("a.hs", "main = f (a =? \"b\" --> c \"web @ d\")\n"),
        ("a.hs", "main = a |-- \"b @ c\"\n"),
        ("a.rkt", "(display (list #;1 \"one @ two\"))\n"),
        ("a.rkt", "(f #;\"x\" \"a  \nb\")\n"),
        (
            "a.scala",
            "val q = x.split('\"'); val s = \"\"\"\n a  \n\"\"\"\n",
        ),
        (
            "a.scala",
            "val g = s\"\"\"${\"x\".replace('\"', '_')}  \n tail  \n\"\"\"\n",
        ),
        (
            "a.scala",
            "val p = s\"\"\"\n pay $${ now  \n more  \n\"\"\"\n",
        ),
        ("a.exs", "x = [?\", \"\"\"\n a  \n\"\"\"]\n"),
        (
            "a.ex",
            "@moduledoc ~S\"\"\"\n  Write #{ here  \n  next  \n  \"\"\"\n",
        ),
        ("a.erl", "b() -> [$\", \"one  \n two\"].\n"),
        ("a.erl", "a() -> \"\"\"\"\n  \"\"\"  \n  z  \n  \"\"\"\".\n"),
        ("a.erl", "a() ->\n    $ \n    .\n"),
        ("a.nim", "let c = '\"'; let s = \"\"\"\n one  \n\"\"\"\n"),
        ("a.nim", "let a = re\"\\\"; let b = \"\"\"\n x  \n\"\"\"\n"),
        ("a.jl", "q = ('\"', \"\"\"\n one  \n two\n\"\"\")\n"),
        ("a.jl", "s = raw\"\"\"\necho $(date  \n  )\n\"\"\"\n"),
        ("a.jl", "#= a #= b =# \" =#\ns = \"a  \nb\"\n"),
        ("a.lua", "local s = [====[\na  \n]====]\n"),
        ("a.cmake", "set(x [===[\none  \ntwo\n]===])\n"),
        (
            "a.cmake",
            "#[=======[.rst:\nA 5\" pipe\n#]=======]\nset(y \"one  \ntwo\")\n",
        ),
        ("a.r", "x <- R\"{He said \"hi  \nthere\"}\"\n"),
        (
            "a.graphql",
            "\"\"\"\nUse \\\"\"\" here  \nand  \n\"\"\"\ntype A { b: Int }\n",
        ),
        ("a.groovy", "def s = $/\n path $/$name  \n more  \n/$\n"),
        ("a.groovy", "def n = t /2\ndef s = '''\n a/b  \n c  \n'''\n"),
        (
            "a.el",
            "(eq c ?\")\n(defun h ()\n  \"Doc one  \nsecond  \n\")\n",
        ),
        ("a.el", "(defvar x '|a\"b|)\n(defun f () \"a  \nb\")\n"),
        ("a.el", "(insert-char ? \n   5)\n"),
        (
            "a.dart",
            "/* it's /* b */ ''' */\nvar g = '''\n y  \n''';\n",
        ),
        ("a.fish", "echo 'it\\'s'\nset x 'one  \ntwo'\n"),
        ("justfile", "x := '''\n  one  \n  two\n'''\n"),
        ("Makefile.PL", "print <<'E';\nx  \nE\n"),
        ("install", "#!/usr/bin/perl\nprint 'a @ b';\n"),
        ("todo", "#!/usr/bin/env fish\necho 'a @ b'\n"),
    ]);
    assert!(found.is_empty(), "{}", found.concat());
}

#[test]
fn values_in_common_languages_are_kept_and_reported() {
    let found = changed(&[
        ("a.yaml", "a: 'it''s # b @ c'\n"),
        ("a.yaml", "a: rock\n  'n roll\nb: 'x # one @ two'\n"),
        ("a.yaml", "a: x\n  \"y z\nb: \"c # d @ e\"\n"),
        ("a.yaml", "a: |\n  \"unclosed\nb: \"x # one @ two\"\n"),
        ("a.yaml", "a: >\n  'tis fine\nb: 'x # one @ two'\n"),
        ("a.sql", "SELECT q'~it's -- x @ y~' FROM dual;\n"),
        ("a.sql", "SELECT q'\"it's  \nk\"' FROM dual;\n"),
        (
            "a.sql",
            "/* a /* b */ it's */\nSELECT 'one  \ntwo', 'three  \nfour';\n",
        ),
        ("a.sql", "COPY t (a, b) FROM stdin;\n1\t\n2\tfoo  \n\\.\n"),
        (
            "a.swift",
            "/* a /* it's */ \"\"\" */\nlet h = \"\"\"\n e  \n\"\"\"\n",
        ),
        ("a.rb", "x = 5\nputs(x /1)\nputs \"c/d  \ne\"\n"),
        ("a.rb", "x = @a /2\ny = \"c/d  \ne\"\n"),
        ("a.rb", "puts <<~A + <<~\"\"\n  a\nA\n  b  \n\n"),
        (
            "a.xaml",
            "<R><Style TargetType=\"B\">\n</Style>\n<T>one  \ntwo</T></R>\n",
        ),
        ("a.xml", "<styles><t>a  \nb</t></styles>\n"),
        ("a.xml", "<r><script>a  \nb</script></r>\n"),
        ("a.xml", "<r><style name=\"a\"><i>1  \n2</i></style></r>\n"),
        ("a.svg", "<svg><script>var a=`x  \ny`</script></svg>\n"),
        ("a.html", "<SCRIPT>var a=`x  \ny`</SCRIPT>\n"),
        (
            "a_de.ts",
            "<?xml version=\"1.0\"?>\n<!DOCTYPE TS>\n<TS><source>one  \ntwo</source></TS>\n",
        ),
        ("a.php", "Dear <?= \"Ann\" ?> \n<?= \"Lee\" ?>,\n"),
        ("a.php", "<?php\n?><script>var a=`x  \ny`;</script>\n"),
        ("a.php", "<?php\nf();\n__halt_compiler();\na  \n// b @ c\n"),
        ("Makefile", "override define X\nfoo  \nbar\nendef\n"),
        ("Makefile", "ifndef A\n\tX := foo  \nendif\n"),
        (
            "Makefile",
            ".ONESHELL:\nall:\n\t@x=\"one  \n\ttwo\"\n\techo \"$$x\"\n",
        ),
        ("Makefile", "all:\n\t@echo '\\' 'a # b @ c'\n"),
        ("Dockerfile", "FROM a\nENV M a # b @ c\n"),
        ("a.sh", "echo \"`echo \\\"a  \nb\\\"`\"\n"),
        ("a.sh", "cat <<\"\"\nz  \n\n"),
        ("a.sh", "cat <<''\nz  \n\n"),
        ("a.sh", "cat <<=\nz  \n=\n"),
        ("a.sh", "cat <<$x\nz  \n$x\n"),
        ("a.sh", "echo a\\\n#b \"c  \nd\"\n"),
        ("a.sh", "tail -n 1 \"$0\"\nexit 0\ndata  \n"),
        ("a.ps1", "Write-Host foo ` \nWrite-Host bar\n"),
        ("a.approved.txt", "a @ b  \n"),
        ("Fixtures/a.txt", "a @ b  \n"),
    ]);
    assert!(found.is_empty(), "{}", found.concat());
}

#[test]
fn values_in_prose_are_kept_and_reported() {
    let found = changed(&[
        ("a.txt", ">>> len(\"a @ b\")\n5\n"),
        ("a.rst", ">>> f(1)\n'a  \nb'\n"),
        (
            "a.rst",
            "+--------+-----+\n| a @ b  | c   |\n+--------+-----+\n",
        ),
        (
            "a.rst",
            "========  =====\na @ b     cdef\n========  =====\n",
        ),
        ("a.rst", "a@b\n===\n"),
        ("a.rst", "See `Setup @ Linux`_.\n"),
        ("a.rst", "Para::\n\n> x @ y  \n"),
        ("a.adoc", "<<Setup @ Linux>>\n"),
        ("a.adoc", " $ echo \"a @ b\"\n"),
        ("a.adoc", "[source,sh]\necho \"a @ b\"\n"),
        ("a.adoc", "+echo \"a @ b\"+\n"),
        ("a.adoc", "```\na @ b\n```\n"),
        ("a.adoc", "image::a @ b.png[]\n"),
        ("a.adoc", "link:a@b.html[x]\n"),
        ("README", "Run:\n\n    f \"a @ b\"\n"),
        ("a.md", "- a\n\n      code @ x\n"),
        ("a.md", "1. a\n\n       code @ x\n"),
        ("a.md", "> a\n>\n>     x @ y\n"),
        ("a.md", "<script>var a=\"b @ c\"</script>\n"),
        ("a.md", "<style>\na{content:\"x @ y\"}\n</style>\n"),
        ("a.md", "# A @ B\n\n[a](#a--b)\n"),
        ("a.md", "```\nx\n```\nSee `a @ b` now.\n"),
        ("a.md", "```js\r\nx\r\n```\r\nSee `a @ b` now.\r\n"),
        ("a.md", "<pre>\na @ b\n</pre>\n"),
        ("a.md", "[x][y]\n\n[y]: docs/foo@bar.md\n"),
        ("a.md", "$$ a @ b $$\n"),
        ("a.md", "$a @ b$\n"),
        ("a.md", "---\na: b @ c\n...\nd\n"),
        ("a.mdx", "export const metadata = { title: 'A @ B' }\n"),
        ("a.mdx", "{f('a @ b')}\n"),
    ]);
    assert!(found.is_empty(), "{}", found.concat());
}

#[test]
fn custom_rules_and_runs_from_inside_leave_recorded_folders_alone() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(dir.path().join(".git")).unwrap();
    let inside = dir.path().join("testdata");
    std::fs::create_dir_all(inside.join("a")).unwrap();
    let rules = "[[custom]]\nid = \"a\"\npattern = \"foo\"\nmessage = \"b\"\nreplace = \"bar\"\n";
    std::fs::write(dir.path().join("rasp.toml"), rules).unwrap();
    std::fs::write(inside.join("rasp.toml"), rules).unwrap();
    std::fs::write(inside.join("a/b.py"), "foo = 1  \n").unwrap();
    for from in [dir.path(), &inside] {
        let out = check_fix(from);
        let after = std::fs::read_to_string(inside.join("a/b.py")).unwrap();
        assert_eq!(after, "foo = 1  \n", "{out}");
        assert!(out.contains("trailing-whitespace"), "{out}");
    }
}

#[test]
fn hostile_repeats_take_linear_time() {
    for (name, part) in [
        ("a.txt", "  \r"),
        ("a.yaml", "\"b\":\"c\","),
        ("a.swift", "#/\n"),
        ("a.swift", "a / b "),
        ("a.svelte", "<script></script>"),
        ("a.md", "](`a` "),
        ("a.php", "<?php\n$a = <<<A\nb\nA;\n?>\n"),
        ("a.groovy", "/${"),
        ("a.txt", "----\n"),
        ("a.md", "<pre"),
    ] {
        let time = |size: usize| {
            let dir = tempfile::tempdir().unwrap();
            let text: String = part.chars().cycle().take(size).collect();
            std::fs::write(dir.path().join(name), text).unwrap();
            let started = std::time::Instant::now();
            drop(check_fix(dir.path()));
            started.elapsed().as_secs_f64()
        };
        let small = time(100_000);
        let large = time(800_000);
        assert!(
            large < 24.0_f64.mul_add(small, 20.0),
            "{name} {part:?}: {small:.2}s, then {large:.2}s"
        );
    }
}
