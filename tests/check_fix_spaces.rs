use std::path::Path;
use std::process::Command;

struct Run {
    code: Option<i32>,
    text: String,
}

impl Run {
    fn both(&self) -> &str {
        &self.text
    }
}

fn rasp(dir: &Path, args: &[&str]) -> Run {
    let out = Command::new(env!("CARGO_BIN_EXE_rasp"))
        .args(args)
        .current_dir(dir)
        .env("NO_COLOR", "1")
        .env("RASP_NO_CACHE", "1")
        .env_remove("GITHUB_ACTIONS")
        .output()
        .unwrap();
    Run {
        code: out.status.code(),
        text: format!(
            "{}{}",
            String::from_utf8_lossy(&out.stdout),
            String::from_utf8_lossy(&out.stderr)
        ),
    }
}

fn project(files: &[(&str, &str)]) -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    for (path, text) in files {
        std::fs::write(dir.path().join(path), text).unwrap();
    }
    dir
}

fn read(dir: &Path, path: &str) -> String {
    std::fs::read_to_string(dir.join(path)).unwrap()
}

#[test]
fn check_fix_keeps_spaces_that_belong_to_a_value() {
    let kept = [
        ("a.yaml", "a: |\n  x  \n     \n  y\n"),
        ("b.yaml", "- b: >-  # note\n    x  \n    y\n"),
        ("c.yaml", "a: 1\nb: |\n  x"),
        ("d.yaml", "a: 1\nb: |+\n  x\n\n\n"),
        ("e.yaml", "--- |\nx  \ny\n"),
        ("a.py", "A = \"\"\"x  \ny\"\"\"\n"),
        ("a.js", "const a = `x  \n${b}  \ny`;\n"),
        ("a.go", "package a\n\nvar a = `x  \ny`\n"),
        ("b.py", "a = f\"{\n  b  \n=}\"\n"),
        ("c.py", "a = f\"{b =  \n}\"\n"),
        ("b.jsx", "a = <b title=\"x  \ny\" />;\n"),
        ("z.cpp", "auto a = R\"(x  \ny)\";\n"),
        ("z.cs", "var a = @\"x  \ny\";\n"),
        ("z.swift", "let a = \"\"\"\n  x  \n  \"\"\"\n"),
        ("a.kt", "val a = \"\"\"say \"x  \ny\"\"\"\n"),
        ("a.rs", "const A: &str = r#\"x  \ny\"#;\n"),
        ("a.sql", "select 'x  \ny';\n"),
        ("a.toml", "a = \"\"\"x  \ny\"\"\"\nb = '''x  \ny'''\n"),
        (
            "a.sh",
            "cat <<-'EOF' | sort\nx  \nEOF\necho 'a  \nb' \"c  \nd\" e\\ \n",
        ),
        ("a.rb", "a = <<~TEXT\n  x  \nTEXT\nb = 'x  \ny'\n"),
        (
            "a.php",
            "<p>it's</p>\n<?php\n$a = <<<EOT\nx  \nEOT;\n$b = 'x  \ny';\n",
        ),
        ("b.rb", "a.gsub(/\"/, '')\nb = \"x  \ny\"\nc = %q(x  \ny)\n"),
        ("b.sh", "x=$((1<<n))\ncat <<!\nx  \n!\n"),
        ("f.yaml", "a:\n    |\n  x  \n  y\nb: &c\n  >-\n  x  \n  y\n"),
        ("b.sql", "select $$it's x  \ny$$;\n"),
        (
            "a.swift",
            "let a = #\"C:\\\"#\nlet b = \"\"\"\nx  \ny\n\"\"\"\n",
        ),
        ("a.cs", "var a = $\"{f(\"q\")}\" + @\"x  \ny\";\n"),
        ("a.ps1", "$a = @\"\nsay \"x\"  \n\"@\n"),
        ("a.tf", "a = <<-EOT\n  x  \nEOT\n"),
        ("a.nix", "{ a = ''\n  x  \n''; }\n"),
        ("a.ex", "a = \"\"\"\nx  \n\"\"\"\n"),
        (
            "a.html",
            "<pre>x  \ny</pre>\n<script>a = `x  \ny`;</script>\n",
        ),
        ("a.vue", "<template>\n  <pre>x  \ny</pre>\n</template>\n"),
        ("a.patch", "--- a\n+++ b\n@@ -1 +1 @@\n-x  \n+x\n"),
        ("a.tsv", "a\tb\n1\t\n"),
    ];
    let dir = project(&kept);
    let fixed = rasp(
        dir.path(),
        &[
            "check",
            "--fix",
            "--rule",
            "trailing-whitespace",
            "--rule",
            "final-newline",
        ],
    );
    assert_eq!(fixed.code, Some(0), "{}", fixed.both());
    for (path, text) in kept {
        assert_eq!(read(dir.path(), path), text, "{path}");
    }
}

#[test]
fn check_fix_removes_spaces_next_to_values() {
    let cases = [
        (
            "a.yaml",
            "a: |  \n  x\n  \n  y\nb: 1  \nc: [1,  \n  2]\n- d: |\n    x\n  e: 1  \n\n\n",
            "a: |\n  x\n\n  y\nb: 1\nc: [1,\n  2]\n- d: |\n    x\n  e: 1\n",
        ),
        ("b.yaml", "a: |-\n  x", "a: |-\n  x\n"),
        ("c.yaml", "a: |\n  x\n\n\n", "a: |\n  x\n"),
        (
            "a.py",
            "A = \"\"\"x\"\"\"  \n# it's  \nB = 'x'  \n",
            "A = \"\"\"x\"\"\"\n# it's\nB = 'x'\n",
        ),
        (
            "a.js",
            "a(`x`);  \nb(`${c(  \n)}`);\n",
            "a(`x`);\nb(`${c(\n)}`);\n",
        ),
        (
            "a.sh",
            "# it's  \ncat <<EOF  \nx\nEOF\necho $((1 << x))  \n",
            "# it's\ncat <<EOF\nx\nEOF\necho $((1 << x))\n",
        ),
        (
            "a.sql",
            "-- it's  \nselect 'x'  \n",
            "-- it's\nselect 'x'\n",
        ),
        ("a.html", "<p>it's  \n</p>\n", "<p>it's\n</p>\n"),
        ("a.txt", "it's  \nx\n", "it's\nx\n"),
    ];
    let files: Vec<(&str, &str)> = cases.iter().map(|&(path, text, _)| (path, text)).collect();
    let dir = project(&files);
    let fixed = rasp(
        dir.path(),
        &[
            "check",
            "--fix",
            "--rule",
            "trailing-whitespace",
            "--rule",
            "final-newline",
        ],
    );
    assert_eq!(fixed.code, Some(0), "{}", fixed.both());
    for (path, _, text) in cases {
        assert_eq!(read(dir.path(), path), text, "{path}");
    }
}

#[test]
fn check_fix_reads_quotes_as_each_language_does() {
    let kept = [
        ("escaped.py", "A = \"\"\"x \\\"\"\" y  \nz\"\"\"\n"),
        ("raw.cpp", "auto a = R\"x(say \"hi  \nthere)x\";\n"),
        ("verbatim.cs", "var a = @\"C:\\\";\nvar b = @\"x  \ny\";\n"),
        ("tick.go", "package a\n\nvar a = `C:\\`\nvar b = `x  \ny`\n"),
        (
            "four.kt",
            "val a = \"\"\"say \"x\"\"\"\"\nval b = \"\"\"x  \ny\"\"\"\n",
        ),
        (
            "nested.sh",
            "a=\"$(cat <<EOF\nsay \"hi  \n  EOF\nx  \nEOF\n)\"\nb=$'it\\'s  \nc'\n",
        ),
        ("last.sh", "cat <<EOF\nx  "),
        ("data.rb", "a = DATA.read\n__END__\nx  \ny\n\n\n"),
        ("open.py", "a = \"\"\"x"),
        ("escaped.sql", "select 'it\\'s', 'x  \ny';\n"),
        ("literal.toml", "a = 1 # it's\nb = '''x  \ny'''\n"),
        ("escaped.nix", "{ a = ''\n  '''x  \n  ''${y}  \n''; }\n"),
        ("Dockerfile", "RUN cat <<EOF > a\nx  \nEOF\n"),
        ("continued.c", "// a \\  \nint b;\n"),
        ("root.yaml", "--- |\nx  \n\t\ny\n"),
        ("item.yaml", "- - a: |\n      x  \n    b: 1\n"),
        ("tagged.yaml", "a: &b !!str |-\n  x  \n"),
        ("crlf.yaml", "a: |\r\n  x  \r\n  y\r\n"),
    ];
    let dir = project(&kept);
    let fixed = rasp(dir.path(), &["check", "--fix"]);
    for (path, text) in kept {
        assert_eq!(read(dir.path(), path), text, "{path}: {}", fixed.both());
        assert!(fixed.both().contains(path), "{path}: {}", fixed.both());
    }
}

#[test]
fn check_fix_sees_where_a_string_ends() {
    let cases = [
        ("a.sh", "cat <<EOF\nx\nEOF\na  \n", "cat <<EOF\nx\nEOF\na\n"),
        ("b.sh", "a=$((1 << b))  \nc  \n", "a=$((1 << b))\nc\n"),
        (
            "a.rb",
            "class << self  \n  self  \nend\n",
            "class << self\n  self\nend\n",
        ),
        (
            "a.php",
            "<p>it's</p>  \n<?php // it's ?>\n<?php\n$a = 1;  \n",
            "<p>it's</p>\n<?php // it's ?>\n<?php\n$a = 1;\n",
        ),
        (
            "Dockerfile",
            "LABEL a=it's\nRUN b  \n",
            "LABEL a=it's\nRUN b\n",
        ),
        (
            "a.toml",
            "a = 1 # it's  \nb = 'c'  \n",
            "a = 1 # it's\nb = 'c'\n",
        ),
        (
            "a.cs",
            "var a = @\"say \"\"x\"\"\";  \n",
            "var a = @\"say \"\"x\"\"\";\n",
        ),
        (
            "plain.yaml",
            "a: x |  \n  y  \nb: \"c |\"  \n",
            "a: x |\n  y\nb: \"c |\"\n",
        ),
        (
            "bom.txt",
            "\u{feff}a  \r\n\u{e4}\t\r\n",
            "\u{feff}a\r\n\u{e4}\r\n",
        ),
    ];
    let files: Vec<(&str, &str)> = cases.iter().map(|&(path, text, _)| (path, text)).collect();
    let dir = project(&files);
    let fixed = rasp(dir.path(), &["check", "--fix"]);
    for (path, _, text) in cases {
        assert_eq!(read(dir.path(), path), text, "{path}: {}", fixed.both());
    }
}

#[test]
fn check_and_fmt_agree_about_the_end_of_a_handlebars_file() {
    for name in ["page.hbs", "page.handlebars"] {
        let dir = project(&[(name, "<p>{{title}}</p>\n")]);
        for (args, clean) in [
            (&["fmt"][..], "formatted"),
            (&["check", "--fix"], "no problems"),
            (&["fmt", "--check"], "0 files need formatting"),
            (&["check"], "no problems"),
        ] {
            let run = rasp(dir.path(), args);
            assert_eq!(run.code, Some(0), "{name}: {args:?}: {}", run.both());
            assert!(
                run.both().contains(clean),
                "{name}: {args:?}: {}",
                run.both()
            );
        }
        assert_eq!(read(dir.path(), name), "<p>{{title}}</p>", "{name}");
    }
}
