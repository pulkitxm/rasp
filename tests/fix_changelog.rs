use std::path::Path;
use std::process::Command;

fn fixed(command: &str, name: &str, text: &str) -> (String, String) {
    let dir = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(dir.path().join(".git")).unwrap();
    let config = "[rules]\nno-crlf = \"error\"\n";
    std::fs::write(dir.path().join("rasp.toml"), config).unwrap();
    std::fs::write(dir.path().join(name), text).unwrap();
    let run = |dir: &Path| {
        let output = Command::new(env!("CARGO_BIN_EXE_rasp"))
            .args([command, "--fix", "--format", "compact"])
            .current_dir(dir)
            .env("RASP_NO_CACHE", "1")
            .env_remove("GITHUB_ACTIONS")
            .output()
            .unwrap();
        let said = String::from_utf8(output.stdout).unwrap();
        (
            std::fs::read_to_string(dir.join(name)).unwrap(),
            said.lines()
                .filter(|line| line.starts_with(name))
                .collect::<Vec<_>>()
                .join("\n"),
        )
    };
    let first = run(dir.path());
    assert_eq!(run(dir.path()), first, "{name}: a second fix is the same");
    first
}

#[test]
fn every_example_of_the_changelog_of_check_holds() {
    let value = "(not fixed: part of a value)";
    let unknown = "(not fixed: rasp does not know this format)";
    let apart = "(not fixed: it keeps two characters apart)";
    for (name, text, after, reason) in [
        (
            "a.py",
            "text = \"\"\"a  \nb\n\"\"\"\nc = 1  \n",
            "text = \"\"\"a  \nb\n\"\"\"\nc = 1\n",
            value,
        ),
        (
            "a.sh",
            "cat <<EOF\na  \nEOF\necho b  \n",
            "cat <<EOF\na  \nEOF\necho b\n",
            value,
        ),
        (
            "a.yaml",
            "a: |\n  b  \n  c\nd: 1  \n",
            "a: |\n  b  \n  c\nd: 1\n",
            value,
        ),
        ("notes.xyz", "a  \nb\n", "a  \nb\n", unknown),
        (
            "a.jsx",
            "const a = <p>use ` here</p>;  \nconst b = `c  \n`;\n",
            "const a = <p>use ` here</p>;\nconst b = `c  \n`;\n",
            value,
        ),
        (
            "a.vue",
            "<template>\n  <p>{{ `a  \n` }}</p>  \n</template>\n",
            "<template>\n  <p>{{ `a  \n` }}</p>\n</template>\n",
            value,
        ),
        (
            "b.html",
            "<p title=\"a  \nb\" class=\"c  \nd\">  \n</p>\n",
            "<p title=\"a  \nb\" class=\"c\nd\">\n</p>\n",
            value,
        ),
        (
            "a.php",
            "<?php\n$a = 1;  \n__halt_compiler();\na  \n\n",
            "<?php\n$a = 1;\n__halt_compiler();\na  \n\n",
            value,
        ),
        ("a.ex", "a = 'b  \n'  \n", "a = 'b  \n'\n", value),
        ("a.psv", "a|b  \n", "a|b  \n", ""),
        ("a.ts", "let a = 1;\n   ", "let a = 1;\n", ""),
        ("b.ts", "let a = 1;\n  \n\n", "let a = 1;\n", ""),
        ("a.csv", "a,b\n1,2\n\n", "a,b\n1,2\n\n", value),
        ("a.bat", "echo a\r\n", "echo a\r\n", unknown),
        ("e.ts", "/* *\u{200b}/ */\n", "/* *\u{200b}/ */\n", apart),
        (
            "a.html",
            "<p>a\u{200b}b</p>\n",
            "<p>a\u{200b}b</p>\n",
            value,
        ),
        ("d.ts", "let a\u{200b} = 1;\n", "let a = 1;\n", ""),
    ] {
        let (now, said) = fixed("check", name, text);
        assert_eq!(now, after, "{name} {said}");
        assert!(said.contains(reason), "{name} {said}");
        assert_eq!(said.is_empty(), reason.is_empty(), "{name} {said}");
    }
}

#[test]
fn a_missing_line_break_is_the_one_of_the_file() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(dir.path().join(".git")).unwrap();
    let file = dir.path().join("a.ts");
    std::fs::write(&file, "let a = 1;\r\nlet b = 2;").unwrap();
    let status = Command::new(env!("CARGO_BIN_EXE_rasp"))
        .args(["check", "--fix", "-q"])
        .current_dir(dir.path())
        .status()
        .unwrap();
    assert!(status.success());
    let now = std::fs::read_to_string(&file).unwrap();
    assert_eq!(now, "let a = 1;\r\nlet b = 2;\r\n");
}

#[test]
fn every_example_of_the_changelog_of_spell_holds() {
    let wrong = ["reci", "eve"].concat();
    let line = format!("they {wrong} the text here");
    for (name, text, reason) in [
        ("a.md", format!("{line}\n"), ""),
        ("b.ts", format!("// {line}\nlet a = 1;\n"), ""),
        ("c.ts", format!("let {wrong} = 1;\n"), "part of code"),
        (
            "d.ts",
            format!("let {wrong} = 1;\n// {line}\n"),
            "it may be a name",
        ),
        ("e.py", format!("print(\"{wrong}\")\n"), "part of a value"),
        ("f.yaml", format!("key: {wrong}\n"), "part of a value"),
        ("g.md", format!("# {wrong}\n"), "not in a plain paragraph"),
        (
            "h.txt",
            format!("{line}\n"),
            "rasp does not know this format",
        ),
    ] {
        let (now, said) = fixed("spell", name, &text);
        if reason.is_empty() {
            assert_eq!(now, text.replace(&wrong, "receive"), "{name}");
            assert_eq!(said, "", "{name}");
        } else {
            assert_eq!(now, text, "{name}");
            let reason = format!("(not fixed: {reason})");
            assert!(said.contains(&reason), "{name} {said}");
        }
    }
}
