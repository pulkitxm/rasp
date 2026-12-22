use std::path::{Path, PathBuf};
use std::process::Command;

const UNSAFE: &str = "fun f() {\n    try {\n        g()\n    }\n    // Why\n    catch (e: Exception) {\n        h()\n    }\n}\n";

const BARS: &str = "fun f(x: Any) =\n    when (x) {\n        1 -> x is Int\n            || x is Long\n        else -> false\n    }\n";

fn project(files: &[(&str, &str)]) -> (tempfile::TempDir, PathBuf) {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().canonicalize().unwrap();
    for (name, text) in files {
        std::fs::write(root.join(name), text).unwrap();
    }
    (dir, root)
}

fn rasp(root: &Path, args: &[&str]) -> (Option<i32>, String) {
    let output = Command::new(env!("CARGO_BIN_EXE_rasp"))
        .args(args)
        .current_dir(root)
        .env("PATH", root.join("empty"))
        .env_remove("JAVA_HOME")
        .env_remove("GITHUB_ACTIONS")
        .output()
        .unwrap();
    let text = String::from_utf8_lossy(&output.stdout) + String::from_utf8_lossy(&output.stderr);
    (output.status.code(), text.into_owned())
}

fn read(root: &Path, name: &str) -> String {
    std::fs::read_to_string(root.join(name)).unwrap()
}

#[test]
fn kotlin_is_formatted_and_linted_without_java() {
    let (_dir, root) = project(&[("Main.kt", "fun  main( ){println(\"a\")}\n")]);
    let (code, text) = rasp(&root, &["lint", "."]);
    assert_eq!(code, Some(1), "{text}");
    assert!(
        text.contains("ktlint/standard/no-multi-spaces") && !text.contains("Java"),
        "{text}"
    );
    let (code, text) = rasp(&root, &["fmt", "."]);
    assert_eq!(code, Some(0), "{text}");
    assert_eq!(
        read(&root, "Main.kt"),
        "fun main() {\n    println(\"a\")\n}\n"
    );
    let (code, text) = rasp(&root, &["lint", "."]);
    assert_eq!(code, Some(0), "{text}");
}

#[test]
fn a_file_the_rules_would_break_is_left_as_it_was() {
    let (_dir, root) = project(&[("Unsafe.kt", UNSAFE)]);
    for args in [["fmt", "."].as_slice(), &["lint", "--fix", "."]] {
        let (code, text) = rasp(&root, args);
        assert_ne!(code, Some(0), "{text}");
        assert!(text.contains("not valid Kotlin"), "{text}");
        assert_eq!(read(&root, "Unsafe.kt"), UNSAFE);
    }
}

#[test]
fn a_line_that_starts_with_a_bar_keeps_it() {
    let bars = |text: &str| text.matches('|').count();
    for args in [["fmt", "."].as_slice(), &["lint", "--fix", "."]] {
        let (_dir, root) = project(&[("Bars.kt", BARS)]);
        let (_, text) = rasp(&root, args);
        let formatted = read(&root, "Bars.kt");
        assert_ne!(formatted, BARS, "{text}");
        assert_eq!(bars(&formatted), bars(BARS), "{formatted}");
    }
}

#[test]
fn a_syntax_error_is_reported_with_its_position() {
    let source = "fun main( {\n";
    let (_dir, root) = project(&[("Bad.kt", source)]);
    let (code, text) = rasp(&root, &["fmt", "."]);
    assert_eq!(code, Some(2), "{text}");
    assert_eq!(text.matches("1:10").count(), 1, "{text}");
    assert_eq!(read(&root, "Bad.kt"), source);
    let (code, text) = rasp(&root, &["lint", "."]);
    assert_eq!(code, Some(1), "{text}");
    assert!(text.contains("Not a valid Kotlin file"), "{text}");
}

const LOOPS_WITHOUT_BODIES: &str = r#"class Drain {
    var count = 1; get() = field

    fun run(queue: java.util.Queue<Int>) {
        while (queue.poll() != null); set(0)
        while (queue.poll() != null); set(count) { it }
        for (i in 1..2); set(1)
        if (queue.isEmpty()); set(2)
    }

    val sql = """
        begin;
        set role admin;
        var a = 1;
            private set
        var b = 1; private set
    """
    val text = "a; ${count.let { if (it > 1) "b; private set" else "c" }}"; private set
}
"#;

const LOOPS_FORMATTED: &str = r#"class Drain {
    var count = 1
        get() = field

    fun run(queue: java.util.Queue<Int>) {
        while (queue.poll() != null);
        set(0)
        while (queue.poll() != null);
        set(count) { it }
        for (i in 1..2);
        set(1)
        if (queue.isEmpty()) ;
        set(2)
    }

    val sql = """
        begin;
        set role admin;
        var a = 1;
            private set
        var b = 1; private set
    """
    val text = "a; ${count.let { if (it > 1) "b; private set" else "c" }}"
        private set
}
"#;

const LOOPS_IN_A_SCRIPT: &str = "fun set(i: Int) {}\nval y = 2;\nset(0)\nwhile (y > 2); set(0)\n";

const SCRIPT_FORMATTED: &str = "fun set(i: Int) {}\nval y = 2;\nset(0)\nwhile (y > 2);\nset(0)\n";

const EMPTY_ELSE: &str =
    "fun run(a: Boolean) {\n    if (a) set(1) else; set(0)\n    val  b = 1\n}\n";

#[test]
fn semicolons_of_empty_loops_and_of_text_stay() {
    let files = [
        ("Drain.kt", LOOPS_WITHOUT_BODIES, LOOPS_FORMATTED),
        ("drain.main.kts", LOOPS_IN_A_SCRIPT, SCRIPT_FORMATTED),
        ("Else.kt", EMPTY_ELSE, EMPTY_ELSE),
    ];
    for args in [["fmt", "."].as_slice(), &["lint", "--fix", "."]] {
        let (_dir, root) = project(&files.map(|(name, source, _)| (name, source)));
        for run in 1..=2 {
            let (_, text) = rasp(&root, args);
            for (name, _, expected) in files {
                assert_eq!(
                    read(&root, name),
                    expected,
                    "{name} after run {run} of rasp {args:?}\n{text}"
                );
            }
        }
    }
}
