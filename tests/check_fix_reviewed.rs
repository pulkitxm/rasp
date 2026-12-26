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

fn dashed(text: &str) -> String {
    let mut before = ' ';
    let mut rest = text.chars().peekable();
    let mut found = String::new();
    while let Some(c) = rest.next() {
        let is_name = |c: &char| c.is_alphabetic() || *c == '"';
        let is_sign = !before.is_alphanumeric() && rest.peek().is_some_and(is_name);
        found.push(if c == '@' && !is_sign { '\u{2014}' } else { c });
        before = c;
    }
    found
}

fn changed(cases: &[(&str, &str)]) -> Vec<String> {
    let dir = tempfile::tempdir().unwrap();
    for (number, (name, text)) in cases.iter().enumerate() {
        let path = dir.path().join(number.to_string()).join(name);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, dashed(text)).unwrap();
    }
    let out = check_fix(dir.path());
    cases
        .iter()
        .enumerate()
        .filter_map(|(number, (name, text))| {
            let rel = format!("{number}/{name}");
            let after = std::fs::read_to_string(dir.path().join(&rel)).unwrap();
            let is_kept = after == dashed(text);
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
        ("tests/a.approved.txt", "a @ b  \n"),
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
fn values_behind_a_regex_and_in_page_text_are_kept_and_reported() {
    let found = changed(&[
        (
            "a.vue",
            "<script>if (a) /`/.test(x); const z = `a  \nb`;</script>\n",
        ),
        (
            "a.html",
            "<script>if (a) /`/.test(x); const z = `a  \nb`;</script>\n",
        ),
        (
            "a.astro",
            "---\nif (a) /`/.test(x); const z = `a  \nb`;\n---\n",
        ),
        (
            "a.svelte",
            "<script>if (a) /'/.test(x); const z = '// a @ b';</script>\n",
        ),
        (
            "a.svelte",
            "<script>if (a) /[/*]/.test(x); const z = `a  \nb`; /* */</script>\n",
        ),
        (
            "a.ts",
            "if (a) /\"/.test(x); const u = \"http://b @ c\"; let let = ;\n",
        ),
        (
            "a.php",
            "<script>if (a) /`/.test(x); const z = `a  \nb`;</script><?php f();\n",
        ),
        ("a.vue", "<p>`</p><p>{{ `a  \nb` }}</p>\n"),
        ("a.svelte", "<p>it`s</p>\n{@html `a  \nb`}\n"),
        ("a.ps1", "$a = \u{201c}x # c @ d\u{201d}\n"),
        ("a.ps1", "$a = \u{201c}x  \ny\u{201d}\n"),
        ("a.ps1", "$a = \u{2018}x  \ny\u{2019}\n"),
    ]);
    assert!(found.is_empty(), "{}", found.concat());
}

#[test]
fn comments_that_a_program_reads_are_kept_and_reported() {
    let found = changed(&[
        (
            "a.go",
            "package a\n\n//go:embed \"x @ y.txt\"\nvar a string\n",
        ),
        ("a.go", "package a\n\n//go:generate echo \"a @ b\"\n"),
        (
            "a.go",
            "package a\n\n// char *s = X(a @ b);\nimport \"C\"\n",
        ),
        (
            "a_test.go",
            "package a\n\nfunc ExampleA() {\n\tA()\n\t// Output: a @ b\n}\n",
        ),
        ("a.sql", "/*!50001 SELECT 'x @ y' */;\n"),
        ("a.js", "import(/* webpackChunkName: \"a @ b\" */ './a');\n"),
        ("a.ts", "/// <reference path=\"a @ b.ts\" />\n"),
        (
            "a.rs",
            "/// ```\n/// assert_eq!(f(), \"x @ y\");\n/// ```\nfn f() {}\n",
        ),
        (
            "a.php",
            "<?php\n/** @Route(\"/a @ b\") */\nfunction a() {}\n",
        ),
        ("a.py", "# /// script\n# description = \"a @ b\"\n# ///\n"),
        ("a.sh", "#!/bin/sh\n# a @ b\nsed -n 2p \"$0\"\n"),
        (
            "Makefile",
            "help: ## a @ b\n\t@grep '##' $(MAKEFILE_LIST)\n",
        ),
    ]);
    assert!(found.is_empty(), "{}", found.concat());
}

#[test]
fn the_report_after_a_fix_is_the_report_of_the_next_run() {
    let dir = tempfile::tempdir().unwrap();
    let rules = "[rules]\nmax-file-size = { level = \"error\", max_bytes = 20 }\n";
    std::fs::write(dir.path().join("rasp.toml"), rules).unwrap();
    std::fs::write(dir.path().join("a.txt"), "a".repeat(20)).unwrap();
    let first = check_fix(dir.path());
    let second = check_fix(dir.path());
    assert!(
        first.contains("a.txt:1:1: error [max-file-size] 21 bytes"),
        "{first}"
    );
    assert!(
        second.contains("a.txt:1:1: error [max-file-size] 21 bytes"),
        "{second}"
    );
}

#[test]
fn values_that_a_second_round_of_attacks_found_are_kept() {
    let found = changed(&[
        (
            "a.yaml",
            "data:\n  motd: |\n    first  \n{{- if .Values.debug }}\n    second  \n      third\n    # note @ keep\n{{- end }}\n",
        ),
        ("a.yaml", "a: {{ printf \"%q\" \"one # two @ three\" }}\n"),
        (
            "a.js",
            "/**\n * @openapi\n * /a:\n *   description: one @ two\n */\n",
        ),
        ("a.rb", "# rubocop:disable Style/Foo @ reason\n"),
        (
            "a.sql",
            "/*!50003 CREATE TRIGGER t BEFORE INSERT ON a FOR EACH ROW SET NEW.b = 'one  \ntwo' */;\n",
        ),
        (
            "a.sh",
            "shopt -s extglob\n[[ $line == *([[:space:]])#* ]] && echo \"one\n  \ntwo  \nthree\"\n",
        ),
        ("a.sh", "echo $(echo a)#b \"c @ d\"\n"),
        ("a.sh", "echo `echo a`#b \"c @ d\"\n"),
        (
            "a.sh",
            "trim() {\n  echo \"${1%'\"'}\"\n}\nmsg=\"one  \ntwo\"\n",
        ),
        (
            "a.sh",
            "sed '1,/^__DATA__$/d' \"${0}\"\nexit 0\n__DATA__\nx  \n",
        ),
        ("a.sh", "awk 'f; /^__D__$/{f=1}' \"$0\"; exit\n__D__\nx  \n"),
        ("a.sh", "exec tail -n 1 \"$0\"\nx  \n"),
        (
            "a.sh",
            "\"$( ! case a in a) echo \"b # c @ d\" ;; esac )\"\n",
        ),
        ("a.rb", "p ?\"\ny = \"a  \nb\"\n"),
        ("a.rb", "x = %-it's-\ny = 'a  \nb'\n"),
        ("a.rb", "=begin it's\nq\n=end \" z\ny = 'a  \nb'\n"),
        (
            "a.rs",
            "fn f() { m!['\\'','\"']; let a = \"one  \ntwo\"; }\n",
        ),
        (
            "a.c",
            "int f(char c) { switch (c) { case'\"': return 1; } puts(\"http://a @ b\"); }\n",
        ),
        (
            "a.java",
            "char f() { return'\"'; }\nString a = \"http://a @ b\";\n",
        ),
        (
            "a.c",
            "#if 0\nA 5\" pipe\n#endif\nchar *a = \"http://a @ b\";\n",
        ),
        (
            "a.cpp",
            "#if 0\nA 5\" pipe\n#endif\nauto a = R\"(a  \nb)\";\n",
        ),
        ("a.cpp", "// C:\\dir\\\n\" @ x\nauto a = R\"(a  \nb)\";\n"),
        (
            "a.cs",
            "var a = $@\"{d[\"root\"]}\\logs\\\";\nvar s = @\"one  \ntwo\";\n",
        ),
        (
            "a.cs",
            "var a = $\"{Path.Combine(@\"C:\\\", x)}\";\nvar s = @\"one }  \ntwo\";\n",
        ),
        (
            "a.nix",
            "let f'' = x: x; s = ''\n  one  \n  two\n''; in f'' s\n",
        ),
        (
            "a.sql",
            "REM Don't run as SYS\nINSERT INTO t VALUES ('one  \ntwo');\n",
        ),
        ("a.sql", "\\copy t (a, b) from stdin\n1\t\n\\.\n"),
        (
            "a.sql",
            "CREATE FUNCTION f() AS \"\"\"\n  return \"x -- one @ two\";\n\"\"\";\n",
        ),
        ("Makefile", "P = x\nifdef P\n\t$(P)_A := foo  \nendif\n"),
        ("a.py", "x = 'one\\\r\n# two @ three'\r\n"),
        (
            "a.html",
            "<section><script type=\"text/template\">\none  \ntwo\n</script></section>\n",
        ),
        ("a.vue", "<docs>\none  \ntwo\n</docs>\n"),
        (
            "a.svelte",
            "<script>\n// it`s\n</script>\n{@html `one  \ntwo`}\n",
        ),
        (
            "a.xsl",
            "<x xmlns:xsl=\"http://www.w3.org/1999/XSL/Transform\"><xsl:text>  \n</xsl:text></x>\n",
        ),
        ("a.php", "Hi <?php echo 1; ?>,\n-- \nAnn\n"),
        (
            "ks.cfg",
            "%post\ncat > /etc/motd <<EOF\nhello  \nEOF\n%end\n",
        ),
        (
            "justfile",
            "a:\n    #!/bin/sh\n    cat <<EOF\n    hello  \n    EOF\n",
        ),
        ("a.fish", "echo \"a $(echo \"b\n# c @ d\n\") e\"\n"),
        ("a.luau", "local a = `b \\\n-- a @ b`\n"),
    ]);
    assert!(found.is_empty(), "{}", found.concat());
}

#[test]
fn prose_that_a_second_round_of_attacks_found_is_kept() {
    let found = changed(&[
        ("a.md", "Use ```a``` and `b @ c`.\n"),
        ("a.md", "Type \\` then `b @ c` now.\n"),
        ("a.md", "- Press ` to open\n- Run `b @ c` now\n"),
        ("a.md", "| ` | open |\n|---|---|\n| `b @ c` | y |\n"),
        ("a.md", "Use `` as empty.\n\nThen ``x`` and ``c @ d``.\n"),
        ("a.md", "Example:\n```\nx\n```\n    echo a @ b\n"),
        ("a.md", "a\n\n***\n    echo a @ b\n"),
        ("a.md", "text\n>     echo a @ b\n"),
        ("a.md", "-     echo a @ b\n"),
        (
            "a.md",
            "Example:\n```markdown\n1. Step\n    ```\n    echo a @ b\n    ```\n```\n",
        ),
        (
            "a.md",
            "{% highlight ruby %}\nputs a @ b\n{% endhighlight %}\n",
        ),
        (
            "a.md",
            "{{< highlight go >}}\nfmt.Println(a @ b)\n{{< /highlight >}}\n",
        ),
        ("a.md", "{% include figure.html caption=a @ b %}\n"),
        ("a.md", "{\n  \"title\": a @ b\n}\nc\n"),
        ("a.md", "\\(a @ b\\)\n"),
        ("a.md", "[a]: b.md\n  \"c @ d\"\n"),
        ("a.md", "www.a.com/b@c\n"),
        ("a.md", "pages 3@5 and 2010 @ 2015\n"),
        ("a.md", "<!--\n```\n-->\n\n```\na @ b\n```\n"),
        ("README", "Run:\n    git commit -m a @ b\n"),
        ("a.txt", "Usage:\n  tool --msg \"a @ b\"\n"),
        ("a.txt", "x = \"a @ b\"\n"),
        (
            "a.rst",
            "Setup @ Linux\n-------------\n\nText.\n\nOther section\n-------------\n\nSee `Setup @ Linux`_.\n",
        ),
        (
            "a.rst",
            "===== =====\na @ b cdefg\n\nd @ e fghij\n\nk     l\n===== =====\n",
        ),
    ]);
    assert!(found.is_empty(), "{}", found.concat());
}

#[test]
fn values_that_a_third_round_of_attacks_found_are_kept() {
    let found = changed(&[
        (
            "a.md",
            "- Step:\n- ```sh\n  a\n  ```\n\nText\n\n```\necho b @ c\n```\n",
        ),
        ("a.md", "1. ```sh\n   a\n\n   echo b @ c\n   ```\n"),
        ("a.md", "1. ~~~\n   echo b @ c\n   ~~~\n"),
        ("a.md", "text <!--\n```\n-->\n\n```\necho a @ b\n```\n"),
        ("a.md", "<samp>out @ put</samp>\n"),
        (
            "a.yaml",
            "a: |\n  x  \n{% if y %}\n  z  \n  # n @ o\n{% endif %}\nb: 1\n",
        ),
        (
            "a.yaml",
            "a: |\n  x  \n<% if y %>\n  z  \n<% end %>\nb: 1\n",
        ),
        (
            "a.yaml",
            "a: |\n  x  \n#{{ if y }}\n  z  \n#{{ end }}\nb: 1\n",
        ),
        (
            "tool",
            "#!/bin/bash\n# usage: tool @ does it\nif [ -z \"$1\" ]; then sed -n '2p' \"$0\"; fi\nexit 0\n",
        ),
        (
            "common.mk",
            "## build: compile @ fast\nhelp:\n\t@sed -n 's/^##//p' $(MAKEFILE_LIST)\n",
        ),
        (
            "Makefile",
            "## build: compile @ fast\nhelp:\n\t@grep '^##' Makefile\n",
        ),
        (
            "a.sh",
            "# a @ b\nself=$(realpath \"$0\")\nsed -n '2p' \"$self\"\n",
        ),
        (
            "a.sh",
            "#!/bin/sh\n## a @ b\nawk '\n    /^##/ { print }\n  ' \"$0\"\n",
        ),
        (
            "a.sh",
            "shopt -s extglob\nl='#x'\n[[ $l == @(//*|#*) ]] && echo 'a  \nb'\n",
        ),
        (
            "a.rs",
            "/// ```\n/// let s = \"one\n/// two @ three\n/// four\";\n/// ```\nfn f() {}\n",
        ),
        (
            "a.rs",
            "/// ```\n/// let a = b; // x @ y\n/// ```\nfn f() {}\n",
        ),
        (
            "a.rs",
            "/** a\n```\nlet a = b; // x @ y\n```\n*/\nfn f() {}\n",
        ),
        (
            "a.rb",
            "def a(b, c) = (b + c) / 2\n\nD = <<~TXT\n  one  \n  a/b\n  two  \n  # x @ y\nTXT\n",
        ),
        ("a.rb", "def a(b, c) = Float(b) / c\n\nD = \"a/b  \nc/d\"\n"),
        (
            "a.rb",
            "def a(b); (b) / 2; end\n# and/or don't\ny = 'a  \nb'\n",
        ),
        (
            "a_test.go",
            "package a\n\nfunc ExampleA() {\n\tA()\n\t// OUTPUT:\n\t// b @ c\n}\n",
        ),
        (
            "a.go",
            "package a\n\n/*\n#define X x @ y\n*/\nimport \"C\" // cgo\n",
        ),
        (
            "a.go",
            "package a\n\n/*\n#define X x @ y\n*/\nimport \"C\"; import \"b\"\n",
        ),
        (
            "a.go",
            "package a\n\n/*\n#define X x @ y\n*/\nimport (\"C\")\n",
        ),
        (
            "a.go",
            "package a\n\n/*\n#define X x @ y\n*/\nimport (\n\t\"C\"\n)\n",
        ),
        (
            "a.php",
            "<?php\n/**\n * @OA\\Info(description=\"one\n *   two @ three\n *   four\")\n */\n",
        ),
        (
            "a.go",
            "package a\n\n// @Description one @ two\nfunc a() {}\n",
        ),
        ("a.sh", "#!/bin/sh\n#SBATCH --job-name=one @ two\n"),
        (
            "a.scala",
            "object A {\n  val x = <b>one  \n    two  \n  </b>\n}\n",
        ),
        ("a.el", "(define-key m [?\\\\C-\"] \"one  \ntwo\")\n"),
        (
            "a.xsl",
            "<y:x xmlns:y=\"http://www.w3.org/1999/XSL/Transform\"><y:text>  \n</y:text></y:x>\n",
        ),
    ]);
    assert!(found.is_empty(), "{}", found.concat());
}

#[test]
fn ordinary_files_are_still_fixed() {
    let dir = tempfile::tempdir().unwrap();
    for (number, (name, text, wanted)) in [
        (
            "a.scala",
            "val a = s\"b ${c}\"  \n// it's one @ two\n",
            "val a = s\"b ${c}\"\n// it's one, two\n",
        ),
        (
            "a.ex",
            "defmodule A do  \n  # one @ two\n  @moduledoc \"\"\"\n  a  \n  \"\"\"\nend\n",
            "defmodule A do\n  # one, two\n  @moduledoc \"\"\"\n  a  \n  \"\"\"\nend\n",
        ),
        ("a.lua", "a = 1  \n--[[ b  \n]]\n", "a = 1\n--[[ b  \n]]\n"),
        (
            "a.sh",
            "#!/bin/sh\ncd \"$(dirname \"$0\")\"  \n# one @ two\nexit 0\n",
            "#!/bin/sh\ncd \"$(dirname \"$0\")\"\n# one, two\nexit 0\n",
        ),
        (
            "a.md",
            "Use `a` and ``b`` @ or `c`.\n- He said \"no\" @ twice.\n",
            "Use `a` and ``b``, or `c`.\n- He said \"no\", twice.\n",
        ),
        ("a.md", "- one\n  @ two\n", "- one\n  @ two\n"),
        (
            "a.js",
            "// the `a` helper @ it's \"new\"\n",
            "// the `a` helper, it's \"new\"\n",
        ),
        (
            "a.c",
            "int a = 1'000'000; // it's one @ two\nint b;  \n",
            "int a = 1'000'000; // it's one, two\nint b;\n",
        ),
        (
            "a.cs",
            "var a = $@\"{b[\"c\"]}\";  \nvar d = $\"{e}\"; // one @ two\n",
            "var a = $@\"{b[\"c\"]}\";\nvar d = $\"{e}\"; // one, two\n",
        ),
        (
            "a.txt",
            "One @ two.\n\n- three\n  four @ five\n",
            "One, two.\n\n- three\n  four, five\n",
        ),
        (
            "a.vue",
            "<script>\nconst a = (b + c) / 2  \nconst d = 'e'\n</script>\n",
            "<script>\nconst a = (b + c) / 2\nconst d = 'e'\n</script>\n",
        ),
        (
            "a.yaml",
            "on: push  \njobs:\n  a: ${{ b }} # one @ two\n",
            "on: push\njobs:\n  a: ${{ b }} # one, two\n",
        ),
        (
            "a.nix",
            "{\n  a = ''Small tool'';  \n  b = ''${c}/bin'';  # one @ two\n}\n",
            "{\n  a = ''Small tool'';\n  b = ''${c}/bin'';  # one, two\n}\n",
        ),
        (
            "b.yaml",
            "# one @ two\na: 1  \nb:\n  {{- toYaml .x }}\n",
            "# one, two\na: 1\nb:\n  {{- toYaml .x }}\n",
        ),
        (
            "a.r",
            "#' Add two numbers @ fast\nf <- 1  \n",
            "#' Add two numbers, fast\nf <- 1\n",
        ),
        (
            "b.vue",
            "<template>\n  <a :b=\"`c`\" />\n  <p>d</p>  \n  <a :b=\"`c`\" />\n</template>\n",
            "<template>\n  <a :b=\"`c`\" />\n  <p>d</p>\n  <a :b=\"`c`\" />\n</template>\n",
        ),
        (
            "b.sh",
            "#!/bin/sh\n# one @ two\nexec \"$0\" \"$@\"\n",
            "#!/bin/sh\n# one, two\nexec \"$0\" \"$@\"\n",
        ),
    ]
    .into_iter()
    .enumerate()
    {
        let path = dir.path().join(format!("{number}{name}"));
        std::fs::write(&path, dashed(text)).unwrap();
        let out = check_fix(dir.path());
        let after = std::fs::read_to_string(&path)
            .unwrap()
            .replace('\u{2014}', "@");
        assert_eq!(after, wanted, "{name}: {out}");
    }
}

#[test]
fn a_file_that_cannot_be_fixed_still_reports_its_comments() {
    let dir = tempfile::tempdir().unwrap();
    let rules = "preset = \"none\"\n[rules]\nno-comments = \"error\"\ntodo-comments = \"error\"\n";
    std::fs::write(dir.path().join("rasp.toml"), rules).unwrap();
    let cases = [
        ("a.yaml", "a: \"one\\n\n  two\"\n# TODO four\n"),
        ("b.yaml", "a: |\n  b\n{{ c }}\n# TODO four\n"),
        ("a.sh", "# TODO one\nsed -n 's/^# //p' \"$0\"\n"),
        ("b.sh", "echo \"$0\"\nexit 0\n# TODO one\n"),
        ("c.sh", "x=$( ! case a in a) b ;; esac)\n# TODO one\n"),
        ("a.sql", "COPY t FROM stdin;\n1\n\\.\n-- TODO one\n"),
        ("b.sql", "select q'[a]';\n-- TODO one\n"),
        ("c.sql", "/* a /* TODO b */ c */\n"),
        ("Makefile", ".ONESHELL:\n# TODO one\n"),
        ("a.ps1", "$a = \u{201c}b\u{201d}\n# TODO one\n"),
        ("GNUmakefile", "a = b # TODO c\nd: e ## f\n\techo a # b\n"),
        ("Dockerfile", "FROM a\nRUN b  # TODO c\n"),
        ("d.sh", "# a \"\\\n# TODO '--b' c\"\n"),
        ("a.py", "a = fr'\\{{{1}', '\\\\{2'\n# TODO b\n"),
        ("a.fish", "a 'b\\'c'\n# TODO d\n"),
        (
            "a.rb",
            "def a(b) /[#{b}]/n end\nc = d == %#e e#\n# TODO f\n",
        ),
        ("b.rb", "def a(b) = (b) / 2 # TODO c\ny = z /2 # d\n"),
        ("a.nix", "f'' = 1;\n# TODO one\n"),
        (
            "a.vue",
            "<!-- TODO a -->\n<script>if (a) /`/.test(b)</script>\n",
        ),
    ];
    for (name, text) in cases {
        std::fs::write(dir.path().join(name), text).unwrap();
    }
    let out = check_fix(dir.path());
    for (name, _) in cases {
        for rule in ["no-comments", "todo-comments"] {
            let is_reported = out
                .lines()
                .any(|line| line.starts_with(&format!("{name}:")) && line.contains(rule));
            assert!(is_reported, "{name} {rule}: {out}");
        }
    }
    for found in [
        "GNUmakefile:1:7:",
        "GNUmakefile:2:6:",
        "GNUmakefile:3:9:",
        "d.sh:1:1:",
        "d.sh:2:1:",
    ] {
        assert_eq!(
            out.matches(&format!("{found} error [no-c")).count(),
            1,
            "{out}"
        );
    }
    assert_eq!(out.matches("a.rb:").count(), 2, "{out}");
    assert_eq!(out.matches("b.rb:").count(), 3, "{out}");
    assert_eq!(out.matches("a.fish:").count(), 2, "{out}");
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
fn a_recorded_folder_with_a_config_of_its_own_is_left_alone_outside_git() {
    let dir = tempfile::tempdir().unwrap();
    let nested = dir.path().join("testdata/app");
    std::fs::create_dir_all(&nested).unwrap();
    std::fs::write(dir.path().join("rasp.toml"), "").unwrap();
    std::fs::write(nested.join("rasp.toml"), "").unwrap();
    std::fs::write(nested.join("b.py"), "foo = 1  \n").unwrap();
    std::fs::write(dir.path().join("a.py"), "foo = 1  \n").unwrap();
    let out = check_fix(dir.path());
    let read = |path: &Path| std::fs::read_to_string(path).unwrap();
    assert_eq!(read(&nested.join("b.py")), "foo = 1  \n", "{out}");
    assert_eq!(read(&dir.path().join("a.py")), "foo = 1\n", "{out}");
    assert!(
        out.contains("testdata/app/b.py:1:8: warning [trailing-whitespace]"),
        "{out}"
    );
}

#[test]
fn hostile_repeats_take_linear_time() {
    let numbers: Vec<String> = (0..90_000).map(|n| n.to_string()).collect();
    let fences = format!("```{}\n", numbers.join("\n```"));
    let dashes = format!("// a{} b\n", "\u{2014}".repeat(260_000));
    let returns = format!("a{}\n", "\r".repeat(799_990));
    let repeated = |part: &str| part.chars().cycle().take(800_000).collect::<String>();
    let mut cases = vec![("a.txt", fences), ("a.rs", dashes), ("a.txt", returns)];
    for (name, part) in [
        ("a.txt", "  \r"),
        ("a.yaml", "\"b\":\"c\","),
        ("a.swift", "#/\n"),
        ("a.swift", "a / b "),
        ("a.svelte", "<script></script>"),
        ("a.md", "](`a` "),
        ("a.php", "<?php\n$a = <<<A\nb\nA;\n?>\n"),
        ("a.php", "<?php ?>"),
        ("a.vue", "<script>a()/"),
        ("a.vue", ")/["),
        ("Makefile", "a = # "),
        ("Dockerfile", "a # "),
        ("a.js", ")/["),
        ("a.groovy", "/${"),
        ("a.txt", "----\n"),
        ("a.md", "<pre"),
    ] {
        cases.push((name, repeated(part)));
    }
    for (name, text) in cases {
        let time = |text: &str| {
            let dir = tempfile::tempdir().unwrap();
            let rules = "[rules]\nno-crlf = \"error\"\n";
            std::fs::write(dir.path().join("rasp.toml"), rules).unwrap();
            std::fs::write(dir.path().join(name), text).unwrap();
            let started = std::time::Instant::now();
            drop(check_fix(dir.path()));
            started.elapsed().as_secs_f64()
        };
        let part: String = text.chars().take(100_000).collect();
        let start: String = part.chars().take(24).collect();
        let (mut small, mut large) = (f64::MAX, f64::MAX);
        let is_linear = (0..8).any(|_| {
            small = small.min(time(&part));
            large = large.min(time(&text));
            large < 24.0_f64.mul_add(small, 3.0)
        });
        assert!(is_linear, "{name} {start:?}: {small:.2}s, then {large:.2}s");
    }
}
