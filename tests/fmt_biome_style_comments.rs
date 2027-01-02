#![cfg(feature = "js")]

use std::path::Path;
use std::process::{Command, Output};

fn fmt(folder: &Path, file: &str, text: &str) -> (Output, String) {
    let path = folder.join(file);
    std::fs::write(&path, text).unwrap();
    let output = Command::new(env!("CARGO_BIN_EXE_rasp"))
        .args(["fmt", "--no-cache", file])
        .current_dir(folder)
        .output()
        .unwrap();
    (output, std::fs::read_to_string(&path).unwrap())
}

fn project() -> tempfile::TempDir {
    let folder = tempfile::tempdir().unwrap();
    std::fs::write(folder.path().join("biome.json"), "{}\n").unwrap();
    folder
}

#[test]
fn a_file_whose_comment_the_biome_style_would_drop_stays_as_written() {
    let folder = project();
    for (file, text) in [
        ("a.js", "x = class extends // c\nB {}\n"),
        ("a.js", "x = class extends // c\nB {}\n// c\n"),
        ("a.js", "// c\nx = class extends // c\nB {}\n"),
        ("a.js", "function f() // c\n{ \"use client\"; }\n"),
    ] {
        let (output, written) = fmt(folder.path(), file, text);
        assert!(!output.status.success(), "{text:?}\n{written}");
        let said = [output.stdout, output.stderr].concat();
        let said = String::from_utf8_lossy(&said);
        assert!(said.contains("would lose the comment"), "{text:?}\n{said}");
        assert_eq!(written, text);
    }
}

#[test]
fn a_comment_beside_the_braces_of_an_import_is_kept() {
    let folder = project();
    for text in [
        "import type /* c */ { A } from \"a\";\n",
        "import type { A } /* c */ from \"a\";\n",
    ] {
        let (output, written) = fmt(folder.path(), "a.ts", text);
        assert!(output.status.success(), "{text:?}\n{output:?}");
        assert_eq!(written, text);
    }
}

#[test]
fn comments_that_only_move_or_change_their_indent_are_formatted() {
    let folder = project();
    for (source, expected) in [
        (
            "class A  extends B { /* a */ }  // b\n",
            "class A extends B {\n\t/* a */\n} // b\n",
        ),
        (
            "if (a) {\n    /**\n     * b\n     */\n  c() // d   \n}\n",
            "if (a) {\n\t/**\n\t * b\n\t */\n\tc(); // d\n}\n",
        ),
        (
            "f( /* a */ );\nf( /* a */ );\n",
            "f(/* a */);\nf(/* a */);\n",
        ),
    ] {
        let (output, written) = fmt(folder.path(), "a.js", source);
        assert!(output.status.success(), "{source:?}\n{output:?}");
        assert_eq!(written, expected);
    }
}

#[test]
fn a_member_whose_type_the_biome_style_would_drop_stays_as_written() {
    let folder = project();
    for (text, lost) in [
        (
            "class A {\n  declare x /* biome-ignore format: k */: number;\n}\n",
            ": number",
        ),
        (
            "abstract class A {\n  abstract x /* biome-ignore format: k */: number;\n}\n",
            ": number",
        ),
        (
            "class A {\n  // a\n  declare x /* biome-ignore format: k */?: string;\n}\n",
            "?: string",
        ),
    ] {
        let (output, written) = fmt(folder.path(), "a.ts", text);
        assert!(!output.status.success(), "{text:?}\n{written}");
        let said = [output.stdout, output.stderr].concat();
        let said = String::from_utf8_lossy(&said);
        assert!(
            said.contains(&format!("would lose the type `{lost}`")),
            "{text:?}\n{said}"
        );
        assert_eq!(written, text);
    }
}

#[test]
fn a_member_that_keeps_its_type_is_formatted_beside_an_ignored_one() {
    let folder = project();
    for (text, expected) in [
        (
            "class A {\n  // biome-ignore format: k\n  declare   x: number;\n  declare   y: number;\n}\n",
            "class A {\n\t// biome-ignore format: k\n\tdeclare   x: number;\n\tdeclare y: number;\n}\n",
        ),
        (
            "class A {\n  // a\n  declare /* biome-ignore format: k */ x?: string;\n}\n",
            "class A {\n\t// a\n\tdeclare /* biome-ignore format: k */ x?: string;\n}\n",
        ),
        (
            "class A {\n  x /* biome-ignore format: k */: number = 1;\n}\n",
            "class A {\n\tx /* biome-ignore format: k */: number = 1;\n}\n",
        ),
    ] {
        let (output, written) = fmt(folder.path(), "a.ts", text);
        assert!(output.status.success(), "{text:?}\n{output:?}");
        assert_eq!(written, expected);
    }
}

#[test]
fn a_choice_that_the_biome_style_would_read_for_minutes_is_named() {
    let folder = project();
    let refuses = |file: &str, text: &str, line: usize| {
        let (output, written) = fmt(folder.path(), file, text);
        assert!(!output.status.success(), "{written}");
        let said = [output.stdout, output.stderr].concat();
        let said = String::from_utf8_lossy(&said);
        assert!(
            said.contains(&format!("is nested too deeply on line {line} for")),
            "{said}"
        );
        assert_eq!(written, text);
    };
    for level in [
        "a ? (b) : c => ",
        "a ? (b) : (c, d) => ",
        "a ? async : async c => ",
    ] {
        refuses("a.js", &format!("b();\nx = {}1;\n", level.repeat(23)), 2);
    }
    let nested = |levels: usize| format!("x = {}1;\n", "a ? (b) : c => ".repeat(levels));
    refuses(
        "a.vue",
        &format!("<script>\n\n{}</script>\n", nested(23)),
        3,
    );
    for text in [nested(12), "x = a ? (b) : c => 1;\n".repeat(4_000)] {
        let (output, written) = fmt(folder.path(), "a.js", &text);
        assert!(output.status.success(), "{output:?}");
        assert_ne!(written, text);
    }
}
