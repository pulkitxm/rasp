use std::path::Path;
use std::process::Command;

fn the() -> String {
    ["te", "h"].concat()
}

fn project() -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(dir.path().join(".git")).unwrap();
    dir
}

fn fixed(files: &[(&str, String)]) -> (Vec<String>, String) {
    let dir = project();
    for (name, text) in files {
        let path = dir.path().join(name);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }
    let report = fix(dir.path());
    let texts: Vec<String> = files
        .iter()
        .map(|(name, _)| std::fs::read_to_string(dir.path().join(name)).unwrap())
        .collect();
    drop(fix(dir.path()));
    for ((name, _), text) in files.iter().zip(&texts) {
        let again = std::fs::read_to_string(dir.path().join(name)).unwrap();
        assert_eq!(&again, text, "{name}: a second fix changes nothing");
    }
    (texts, report)
}

fn spell(dir: &Path, options: &[&str]) -> std::process::Output {
    Command::new(env!("CARGO_BIN_EXE_rasp"))
        .arg("spell")
        .args(options)
        .current_dir(dir)
        .env_remove("GITHUB_ACTIONS")
        .output()
        .unwrap()
}

fn fix(dir: &Path) -> String {
    let output = spell(dir, &["--fix", "--format", "compact"]);
    String::from_utf8(output.stdout).unwrap()
}

fn sentence() -> String {
    format!("they use {} cat with it", the())
}

#[test]
fn words_in_comments_and_prose_are_corrected() {
    let word = the();
    let line = sentence();
    let files = [
        ("a.rs", format!("// {line}\nfn a() {{}}\n")),
        ("b.py", format!("# {line}\r\nx = 1\r\n")),
        ("c d/e.md", format!("\u{feff}{line}\u{2026}.")),
        ("f.md", format!("{line}, and ({word} dog) too")),
        ("g.yaml", format!("# {line}\na: 1\n")),
        ("h.sh", format!("# {line}\nls\n")),
        (
            "i.go",
            format!("package a\n\n/* they use\n   {word} cat with that */\n"),
        ),
        (
            "j.md",
            format!("- a point\n  ```\n  code\n  ```\n\n  {line}.\n\n> {line}.\n"),
        ),
        ("k.html", format!("<!-- {line} -->\n<p>a</p>\n")),
        ("l.sql", format!("-- {line}\nselect 1;\n")),
        ("m.css", format!("/* {line} */\na {{ color: red; }}\n")),
        (
            "n.md",
            format!("\u{e9}\u{4e2d}\n\n{line}, e.g. per second.\n"),
        ),
    ];
    let (texts, report) = fixed(&files);
    for ((name, before), after) in files.iter().zip(texts) {
        assert_eq!(after, before.replace(&word, "the"), "{name}: {report}");
    }
}

#[test]
fn a_heading_and_a_template_in_a_code_block_do_not_keep_the_text() {
    let word = the();
    let line = sentence();
    let before =
        format!("# About {word} cat\n\n{line}.\n\n```yaml\na: ${{{{ b }}}}\n```\n\n:tada: yes\n");
    let (after, report) = fixed(&[("a.md", before.clone())]);
    let corrected = line.replace(&word, "the");
    assert_eq!(after, [before.replace(&line, &corrected)], "{report}");
}

const CODE: &str = "part of code";
const VALUE: &str = "part of a value";
const NAME: &str = "it may be a name";
const FOREIGN: &str = "it may not be English";
const MIGRATION: &str = "a database migration, which is compared by checksum";
const OUTSIDE: &str = "not in a plain paragraph";
const UNKNOWN: &str = "rasp does not know this format";

fn assert_kept(files: &[(&str, &str, String)]) {
    let texts: Vec<_> = files
        .iter()
        .map(|(name, _, text)| (*name, text.clone()))
        .collect();
    let (after, report) = fixed(&texts);
    for ((name, reason, before), after) in files.iter().zip(after) {
        assert_eq!(&after, before, "{name}: {report}");
        let start = format!("{name}:");
        let mut lines = report.lines().filter(|line| line.starts_with(&start));
        let suffix = format!("(not fixed: {reason})");
        assert!(
            lines.clone().count() > 0 && lines.all(|line| line.ends_with(&suffix)),
            "{name}: {report}"
        );
    }
}

#[test]
fn a_value_and_code_keep_their_spelling_and_say_why() {
    let word = the();
    let line = sentence();
    let files = [
        ("a.rs", CODE, format!("fn {word}() {{}}\n")),
        ("b.py", VALUE, format!("x = {{'{word}': 1}}\n")),
        ("c.py", VALUE, format!("\"\"\"{line}.\"\"\"\n")),
        ("d.json", VALUE, format!("{{\"a\": \"{line}\"}}\n")),
        ("e.yaml", VALUE, format!("a: {line}\n")),
        ("f.toml", VALUE, format!("a = \"{line}\"\n")),
        ("g.html", CODE, format!("<p>{line}</p>\n")),
        ("h.md", CODE, format!("They call `{word}` now.\n")),
        ("ha.md", OUTSIDE, format!("They call [this]({word}) now.\n")),
        ("i.md", CODE, format!("Run this:\n\n```\n{line}\n```\n")),
        ("j.md", OUTSIDE, format!("---\nslug: {line}\n---\nText.\n")),
        ("k.md", OUTSIDE, format!("## {line}\n")),
        ("l.md", CODE, format!("Text here:\n\n    {line}\n")),
        ("m.md", OUTSIDE, format!("{line}\n=====\n")),
        (
            "n.md",
            CODE,
            format!("- ```\n  a\n  ```\n\n```\n{line}\n```\n"),
        ),
        ("o.md", OUTSIDE, format!("| a |\n|---|\n| {line} |\n")),
        (
            "p.md",
            OUTSIDE,
            format!("[they use\n{word} cat with it](a) now\n"),
        ),
        ("q.mdx", UNKNOWN, format!("{line}\n")),
        (
            "r.rst",
            UNKNOWN,
            format!(".. code-block:: sh\n\n   {line}\n"),
        ),
        ("s.adoc", UNKNOWN, format!("----\n{line}\n----\n")),
        ("CMakeLists.txt", UNKNOWN, format!("message({line})\n")),
        ("t.txt", UNKNOWN, format!("{line}\n")),
        ("ta.yaml", VALUE, format!("a: 'b\n  # {line}'\n")),
        ("tb.md", OUTSIDE, format!("$$\n{line}\n$$\n")),
        (
            "tc.md",
            OUTSIDE,
            format!("{{% raw %}}\n{line}\n{{% endraw %}}\n"),
        ),
        ("t.unknown", UNKNOWN, format!("{line}\n")),
    ];
    assert_kept(&files);
}

#[test]
fn a_name_and_code_in_a_comment_keep_their_spelling_and_say_why() {
    let word = the();
    let line = sentence();
    let files = [
        (
            "u.rs",
            CODE,
            format!("/// ```\n/// {line}\n/// ```\nfn a() {{}}\n"),
        ),
        (
            "v.go",
            CODE,
            format!("package a\n\n// {line}\nimport \"C\"\n"),
        ),
        (
            "w.go",
            CODE,
            format!("package a\n\n//\t{line}\nvar a = 1\n"),
        ),
        (
            "x.ts",
            CODE,
            format!("/**\n * @example\n * {line}\n */\nlet a = 1;\n"),
        ),
        (
            "y.ts",
            CODE,
            format!("// const {word} = this.value that they use\nlet a = 1;\n"),
        ),
        (
            "z.ts",
            CODE,
            format!("/** @param {word} the cat they use */\nlet a = 1;\n"),
        ),
        (
            "aa.sql",
            CODE,
            format!("-- select {word} from the table\nselect 1;\n"),
        ),
        (
            "ab.yaml",
            CODE,
            format!("#   - {word} is what they use\na: 1\n"),
        ),
    ];
    assert_kept(&files);
}

#[test]
fn a_directive_and_a_comment_inside_a_value_keep_their_spelling() {
    let word = the();
    let line = sentence();
    let files = [
        (
            "by.py",
            CODE,
            format!("# This is:\n# .. code::\n#\n#   {line}\nx = 1\n"),
        ),
        ("bz.sh", VALUE, format!("cat << -E-\n# {line}\n-E-\n")),
        ("Makefile", CODE, format!("A := that\\\n# {line}\n")),
        (
            "cb.md",
            CODE,
            format!("<!-- embedme: {word} with that is -->\n"),
        ),
        (
            "cc.yaml",
            VALUE,
            format!("\"a # b\": |\n  # {line}\nb: 1\n"),
        ),
        ("cd.md", OUTSIDE, format!("::: note\n{line}\n:::\n")),
        (
            "bx.go",
            CODE,
            format!("package a\n\n//go:embed {word} with that\nvar a string\n"),
        ),
        (
            "bb.sql",
            CODE,
            format!("/*!50001 CREATE VIEW {word} AS that from the_table */\n"),
        ),
        (
            "bc.py",
            CODE,
            format!("# renovate: that {word} with the\nx = 1\n"),
        ),
        ("bd.py", CODE, format!("x = 1  # {line}\n")),
        (
            "be.py",
            CODE,
            format!("# /// script\n# {line}\n# ///\nx = 1\n"),
        ),
        (
            "bf.js",
            CODE,
            format!("/* exported {word}, that, with */\nlet a = 1;\n"),
        ),
    ];
    assert_kept(&files);
}

#[test]
fn indented_text_and_other_lines_in_a_comment_keep_their_spelling() {
    let line = sentence();
    let word = the();
    let files = [
        ("bga.c", CODE, format!("/*\n\t\t{line}\n*/\nint a;\n")),
        (
            "bgb.jsx",
            CODE,
            format!("const a = (\n  <p>\n    // {line}\n  </p>\n);\n"),
        ),
        (
            "bg.rs",
            CODE,
            format!("/** x\n\n        {line}\n*/\nfn a() {{}}\n"),
        ),
        (
            "bh.rs",
            CODE,
            format!("/// ```\n#[allow(x)]\n/// {line}\n/// ```\nfn a() {{}}\n"),
        ),
        ("bi.rs", CODE, format!("// #region {line}\nfn a() {{}}\n")),
        (
            "bj.js",
            CODE,
            format!("if (x) /\"/.test(y); let z = \"// {line}\"\n"),
        ),
        ("Dockerfile", CODE, format!("FROM a\nENV A they # {line}\n")),
        (
            "ac.yaml",
            NAME,
            format!("# {word}: the value that they use\na: 1\n"),
        ),
        (
            "ad.rs",
            NAME,
            format!("// TODO({word}): use this when the api is ready\nfn a() {{}}\n"),
        ),
        (
            "ae.rs",
            NAME,
            format!("// they set `{word}` here with it\nfn a() {{}}\n"),
        ),
        (
            "af.rs",
            NAME,
            format!("// they use foo_{word} and {word}.cat with it\nfn a() {{}}\n"),
        ),
        (
            "ag.rs",
            NAME,
            format!("// they use '{word} cat' with it\nfn a() {{}}\n"),
        ),
        (
            "ah.py",
            NAME,
            format!("# they use this with {word} 2.2.5 but not 2.3\nx = 1\n"),
        ),
        (
            "ai.py",
            NAME,
            format!(
                "# {} Wei is the one that they use\nx = 1\n",
                ["Te", "h"].concat()
            ),
        ),
        (
            "aj.py",
            NAME,
            format!("# then multiply the p{} matrix with it\nx = 1\n", "n"),
        ),
        ("am.sh", VALUE, format!("cat <<E\n# {line}\nE\n")),
        (
            "an.md",
            "it may not be English",
            format!("the Katze {word} und mit from the Haus\n"),
        ),
    ];
    assert_kept(&files);
}

#[test]
fn another_language_is_not_turned_into_english() {
    let lines = [
        "Correction pour certains appareils sur the Android",
        "Aktifkan terjemahan lokal with beberapa string dari",
        "Cambiar with the del tema oscuro al tema claro",
        "Installation with av appar som finns i listan",
        "Lade and die Dateien mit einem oder zwei Klicks",
        "Tema colori Material You opzionale from",
        "Suporte a tema Material You opcional",
        "Tema of tekst in beeld",
        "Klik for at vise alternativ data",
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
    let text = format!("// {}\nfn feed({word}: u8) {{}}\n", sentence());
    let (texts, report) = fixed(&[("a.rs", text.clone())]);
    assert_eq!(texts, [text], "{report}");
}

#[test]
fn a_very_long_line_is_left_alone() {
    let line = format!("{} ", sentence()).repeat(3_000);
    let (texts, _) = fixed(&[("a.md", line.clone())]);
    assert_eq!(texts, [line]);
}

#[test]
fn deeply_nested_markdown_is_left_alone() {
    let line = sentence();
    let patterns = [
        "1. ", ">", "> - ", "[", "[a] ", "*", "~a~~b ", "![", "[a]\n", "*a\n", "> \n",
    ];
    for pattern in patterns {
        let text = format!("[a]: b\n\n{}\n\n{line}\n", pattern.repeat(30_000));
        let (texts, report) = fixed(&[("a.md", text.clone())]);
        assert_eq!(texts, [text], "{pattern}: {report}");
    }
}

#[test]
fn the_reason_does_not_change_the_fingerprint_of_a_finding() {
    let line = sentence();
    let fingerprint = |text: &str| {
        let dir = project();
        std::fs::write(dir.path().join("a.rs"), text).unwrap();
        let output = spell(dir.path(), &["--format", "gitlab"]);
        let issues: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
        (
            issues[0]["fingerprint"].clone(),
            issues[0]["description"].clone(),
        )
    };
    let fixable = fingerprint(&format!("// {line}\n"));
    let kept = fingerprint(&format!("a! {line}\n"));
    assert!(fixable.0.is_string());
    assert_eq!(fixable.0, kept.0);
    assert_ne!(fixable.1, kept.1);
}

#[test]
fn a_correction_that_may_be_wrong_is_not_written() {
    let files = [
        ("a.py", NAME, "# vi skal have adresse her\n"),
        ("b.py", FOREIGN, "# geen adress data from server ophalen\n"),
        ("c.py", FOREIGN, "# si responsable not null alors sauver\n"),
        ("d.py", NAME, "# these are lax about the nd suffix\n"),
        ("e.py", NAME, "# the changing filetimes that they need\n"),
        ("f.py", NAME, "# the package recieve is what they need\n"),
        ("g.py", NAME, "# files that they opened can't be seeked\n"),
        ("h.py", NAME, "# the matrix to precess to the right place\n"),
        ("ia.py", NAME, "# rename the wrong recieve in the api\n"),
        ("ib.py", NAME, "# they recieve what the others receive\n"),
        (
            "ic.md",
            NAME,
            "This is the function called\nrecieve that they need.\n",
        ),
        (
            "id.md",
            NAME,
            "This is \"the long text\nthat they recieve here\" now.\n",
        ),
        (
            "ie.py",
            NAME,
            "# this is the option\n# recieve that they need\n",
        ),
        (
            "if.md",
            OUTSIDE,
            "This is <code>a\n\nthat they recieve\n\n</code>\n",
        ),
        (
            "ig.js",
            CODE,
            "a = <p>\n  {x}\n  // that they recieve\n</p>;\n",
        ),
        ("ih.sh", VALUE, "cat <<{A}\n# they recieve the data\n{A}\n"),
        (
            "i.py",
            CODE,
            "# where recieve is not that which they need\n",
        ),
        ("j.py", CODE, "# BEGIN recieve that is what they need\n"),
        ("k.py", CODE, "# Output:\n# they recieve the data\n"),
        ("l.js", CODE, "/*global\n  should, recieve, that, the\n*/\n"),
        (
            "m.sql",
            CODE,
            "/*!50106 CREATE EVENT e DO\n  they recieve the data\n*/;\n",
        ),
        (
            "n.md",
            OUTSIDE,
            "Title: Why they recieve the data\nSlug: a\n\nText.\n",
        ),
        (
            "o.md",
            OUTSIDE,
            "Text.\n\n---\nlayout: a\nabout: they recieve the data\n---\n",
        ),
        ("p.md", OUTSIDE, ".. toctree::\n   they recieve the data\n"),
        ("q.sh", VALUE, "cat <<$'E'\n# they recieve the data\nE\n"),
        ("r.sh", VALUE, "cat << \"\"\n# they recieve the data\n\n"),
        ("s.sh", VALUE, "cat <<@@@\n# they recieve the data\n@@@\n"),
        (
            "t.yaml",
            VALUE,
            "a: 'b' # it's here\nc: 'b\n  # they recieve the data'\n",
        ),
        ("u.yaml", VALUE, "don't: | # b\n  # they recieve the data\n"),
        (
            "Makefile",
            VALUE,
            "override define A\n# they recieve the data\nendef\n",
        ),
        (
            "justfile",
            UNKNOWN,
            "x := '''\n  # they recieve the data\n'''\n",
        ),
        (
            "R__a.sql",
            MIGRATION,
            "-- they recieve the data\nselect 1;\n",
        ),
        (
            "v.vue",
            CODE,
            "<template>\n// they recieve the data\n</template>\n",
        ),
        ("w.html", CODE, "<!-->\nthey recieve the data\n"),
    ];
    let files: Vec<_> = files
        .iter()
        .map(|(name, reason, text)| (*name, *reason, (*text).to_owned()))
        .collect();
    assert_kept(&files);
}

#[test]
fn a_doubtful_correction_is_only_reported() {
    let line = "The driver keeps the file mmaped while it runs.\n".to_owned();
    let (texts, report) = fixed(&[("a.md", line.clone())]);
    assert_eq!(texts, [line], "{report}");
    assert!(report.contains("not fixed: it may be a name"), "{report}");
}

#[test]
fn one_run_corrects_a_word_beside_another_misspelled_word() {
    let (word, other) = (the(), ["rec", "ieve"].concat());
    let (texts, report) = fixed(&[(
        "a.js",
        format!("// we {other} {word} thing here in this comment\n"),
    )]);
    assert_eq!(
        texts,
        ["// we receive the thing here in this comment\n"],
        "{report}"
    );
}
