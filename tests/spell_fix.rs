use std::path::Path;
use std::process::Command;

fn the() -> String {
    ["te", "h"].concat()
}

fn fixed(files: &[(&str, String)]) -> (Vec<String>, String) {
    let dir = tempfile::tempdir().unwrap();
    for (name, text) in files {
        let path = dir.path().join(name);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }
    let report = spell(dir.path());
    let texts: Vec<String> = files
        .iter()
        .map(|(name, _)| std::fs::read_to_string(dir.path().join(name)).unwrap())
        .collect();
    drop(spell(dir.path()));
    for ((name, _), text) in files.iter().zip(&texts) {
        let again = std::fs::read_to_string(dir.path().join(name)).unwrap();
        assert_eq!(&again, text, "{name}: a second fix changes nothing");
    }
    (texts, report)
}

fn spell(dir: &Path) -> String {
    let output = Command::new(env!("CARGO_BIN_EXE_rasp"))
        .args(["spell", "--fix", "--format", "compact"])
        .current_dir(dir)
        .env_remove("GITHUB_ACTIONS")
        .output()
        .unwrap();
    String::from_utf8(output.stdout).unwrap()
}

#[test]
fn words_in_comments_and_prose_are_corrected() {
    let word = the();
    let files = [
        (
            "a.rs",
            format!("// they feed {word} cat today\nfn a() {{}}\n"),
        ),
        ("b.py", format!("# they feed {word} cat\r\nx = 1\r\n")),
        ("c d/e.md", format!("\u{feff}They feed {word} cat\u{2026}")),
        (
            "f.txt",
            format!("they feed {word} cat, and ({word} dog) too\n"),
        ),
        ("g.yaml", format!("# they feed {word} cat\na: 1\n")),
        ("h.sh", format!("# they feed {word} cat\nls\n")),
        (
            "i.go",
            format!("package a\n\n/* they feed\n   {word} cat that is here */\n"),
        ),
    ];
    let (texts, report) = fixed(&files);
    for ((name, before), after) in files.iter().zip(texts) {
        assert_eq!(after, before.replace(&word, "the"), "{name}: {report}");
    }
}

#[test]
fn a_name_a_value_and_code_keep_their_spelling_and_say_why() {
    let word = the();
    let files = [
        ("a.rs", format!("fn {word}() {{}}\n")),
        ("b.py", format!("x = {{'{word}': 1}}\n")),
        ("c.py", format!("\"\"\"They feed {word} cat.\"\"\"\n")),
        ("d.json", format!("{{\"a\": \"feed {word} cat now\"}}\n")),
        ("e.yaml", format!("a: feed {word} cat now\n")),
        ("f.toml", format!("a = \"feed {word} cat now\"\n")),
        (
            "g.html",
            format!("<p id=\"{word}\">feed {word} cat now</p>\n"),
        ),
        ("h.md", format!("Call `{word}` or [this]({word}) now.\n")),
        (
            "i.md",
            format!("Run this:\n\n```\nfeed {word} cat now\n```\n"),
        ),
        ("j.md", format!("---\nslug: feed {word} cat\n---\nText.\n")),
        ("k.md", format!("## Feed {word} cat now\n")),
        ("l.md", format!("Text here:\n\n    feed {word} cat now\n")),
        (
            "m.rs",
            format!(
                "/// ```\n/// feed({word}, cat, now)\n/// let {word} = 1 + 2;\n/// ```\nfn a() {{}}\n"
            ),
        ),
        (
            "n.rs",
            format!("// they set `{word}` here now\nfn a() {{}}\n"),
        ),
        (
            "o.ts",
            format!("/** @param {word} the cat they feed */\nlet a = 1;\n"),
        ),
        (
            "p.rs",
            format!("// they feed foo_{word} and {word}.cat now\nfn a() {{}}\n"),
        ),
        ("q.txt", format!("{word}\n")),
        ("r.sh", format!("cat <<E\n# they feed {word} cat\nE\n")),
        (
            "s.go",
            format!("package a\n\n// int {word} = one two;\nimport \"C\"\n"),
        ),
        (
            "u.py",
            format!("# then multiply the p{} matrix by it\n", "n"),
        ),
        ("t.unknown", format!("they feed {word} cat now\n")),
    ];
    let (texts, report) = fixed(&files);
    for ((name, before), after) in files.iter().zip(texts) {
        assert_eq!(&after, before, "{name}: {report}");
        let mut lines = report.lines().filter(|line| line.starts_with(name));
        assert!(
            lines.clone().count() > 0 && lines.all(|line| line.contains("(not fixed: ")),
            "{name}: {report}"
        );
    }
}

#[test]
fn another_language_is_not_turned_into_english() {
    let lines = [
        "Correction pour certains appareils sur Android",
        "Aktifkan terjemahan lokal beberapa string",
        "Cambiar del tema oscuro al tema claro",
        "Installation av appar som finns i listan",
        "Lade die Dateien mit einem oder zwei Klicks",
        "L\u{f8}sningen er alternativ til denne siden",
    ];
    let files: Vec<(String, String)> = lines
        .iter()
        .enumerate()
        .flat_map(|(number, line)| {
            [
                (format!("{number}.txt"), format!("{line}\n")),
                (format!("{number}.md"), format!("- {line}.\n")),
                (format!("{number}.py"), format!("# {line}\n")),
            ]
        })
        .collect();
    let files: Vec<(&str, String)> = files
        .iter()
        .map(|(name, text)| (name.as_str(), text.clone()))
        .collect();
    let (texts, report) = fixed(&files);
    for ((name, before), after) in files.iter().zip(texts) {
        assert_eq!(&after, before, "{name}: {report}");
    }
    assert!(report.contains("(not fixed: "), "{report}");
}

#[test]
fn a_comment_about_a_name_in_the_same_file_keeps_the_name() {
    let word = the();
    let text = format!("// they feed {word} cat today\nfn feed({word}: u8) {{}}\n");
    let (texts, report) = fixed(&[("a.rs", text.clone())]);
    assert_eq!(texts, [text], "{report}");
}

#[test]
fn a_very_long_line_is_left_alone() {
    let line = format!("{} ", the()).repeat(3_000);
    let (texts, _) = fixed(&[("a.md", line.clone())]);
    assert_eq!(texts, [line]);
}
