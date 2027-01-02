use std::process::Command;

const BIOME: &str = "{\"formatter\":{\"enabled\":true,\"indentStyle\":\"space\"}}\n";

struct Project(tempfile::TempDir);

impl Project {
    fn new(files: &[(&str, &str)]) -> Self {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(dir.path().join(".git")).unwrap();
        for (name, text) in files {
            std::fs::write(dir.path().join(name), text).unwrap();
        }
        Self(dir)
    }

    fn biome(files: &[(&str, &str)]) -> Self {
        let mut all = vec![("biome.json", BIOME)];
        all.extend_from_slice(files);
        Self::new(&all)
    }

    fn run(&self, args: &[&str]) -> (Option<i32>, String) {
        let output = Command::new(env!("CARGO_BIN_EXE_rasp"))
            .args(args)
            .current_dir(self.0.path())
            .env("NO_COLOR", "1")
            .env("RASP_NO_CACHE", "1")
            .env_remove("GITHUB_ACTIONS")
            .output()
            .unwrap();
        let said = [output.stdout, output.stderr].concat();
        (output.status.code(), String::from_utf8(said).unwrap())
    }

    fn read(&self, name: &str) -> String {
        std::fs::read_to_string(self.0.path().join(name)).unwrap()
    }

    fn becomes(&self, name: &str, expected: &str) {
        let (code, said) = self.run(&["fmt"]);
        assert_eq!(code, Some(0), "{said}");
        assert_eq!(self.read(name), expected);
        let (code, said) = self.run(&["fmt", "--check"]);
        assert_eq!(code, Some(0), "{said}");
    }

    fn is_refused(&self, name: &str, before: &str, reason: &str) {
        for args in [&["fmt", "--check"][..], &["fmt"]] {
            let (code, said) = self.run(args);
            assert_eq!(code, Some(2), "{said}");
            assert!(said.contains(name), "{said}");
            assert!(said.contains(reason), "{said}");
            assert_eq!(self.read(name), before);
        }
    }
}

fn in_style_of_biome(name: &str, before: &str, expected: &str) {
    Project::biome(&[(name, before)]).becomes(name, expected);
}

fn refused(name: &str, before: &str, reason: &str) {
    let fine = [(name, before), ("fine.js", "let  a = 1\n")];
    let project = Project::biome(&fine);
    project.is_refused(name, before, reason);
    assert_eq!(project.read("fine.js"), "let a = 1;\n");
}

#[test]
fn a_comment_beside_the_braces_of_an_import_stays_there() {
    for (name, before, expected) in [
        (
            "a.js",
            "import { tea } /* x */ from './tea.js'\nlet a  = 1\n",
            "import { tea } /* x */ from \"./tea.js\";\nlet a = 1;\n",
        ),
        (
            "a.js",
            "import { default as tea } /* x */ from './tea.js'\n",
            "import { default as tea } /* x */ from \"./tea.js\";\n",
        ),
        (
            "a.js",
            "import { \"odd name\" as tea } /* x */ from './tea.js'\n",
            "import { \"odd name\" as tea } /* x */ from \"./tea.js\";\n",
        ),
        (
            "a.ts",
            "import type /* x */ { Tea } from './tea'\n",
            "import type /* x */ { Tea } from \"./tea\";\n",
        ),
        (
            "a.ts",
            "import type { Tea } /* x */ from './tea'\n",
            "import type { Tea } /* x */ from \"./tea\";\n",
        ),
        (
            "a.ts",
            "import { type Tea as Mug } /* x */ from './tea'\n",
            "import { type Tea as Mug } /* x */ from \"./tea\";\n",
        ),
        (
            "a.ts",
            "import type // x\n{ Tea } from './tea'\n",
            "import type // x\n{ Tea } from \"./tea\";\n",
        ),
    ] {
        in_style_of_biome(name, before, expected);
    }
}

#[test]
fn a_second_import_and_equal_comments_keep_theirs() {
    in_style_of_biome(
        "a.js",
        "import { a } /* k0 */ from 'a'\nimport { b } /* k0 */ from 'b'\nimport {c} from 'c'\n",
        "import { a } /* k0 */ from \"a\";\nimport { b } /* k0 */ from \"b\";\nimport { c } from \"c\";\n",
    );
}

#[test]
fn text_in_a_test_table_stays_as_written() {
    for tag in [
        "test.each",
        "test.for",
        "test.prop",
        "it.only.each",
        "test /* ` */.each",
        "test.each /* ` */",
        "test.each<{ a: number }>",
    ] {
        let table = "`\n  a | b\n  ${1} | ${2} // the first\n  ${3}|${4}\n`";
        in_style_of_biome(
            "a.ts",
            &format!("{tag}{table}('adds', () => {{}})\n"),
            &format!("{tag}{table}(\"adds\", () => {{}});\n"),
        );
    }
    for tag in ["test. each", "test\n  .each", "test.\neach"] {
        in_style_of_biome(
            "a.js",
            &format!("{tag}`\na | b\n${{1}} | x${{2}}\n`('adds', () => {{}})\n"),
            "test.each`\na | b\n${1} | x${2}\n`(\"adds\", () => {});\n",
        );
    }
}

#[test]
fn a_tag_in_brackets_makes_the_same_table() {
    in_style_of_biome(
        "a.js",
        "(test.each)`\na | b\n${1} | ${2} x\n`('adds', () => {})\n",
        "test.each`\na | b\n${1} | ${2} x\n`(\"adds\", () => {});\n",
    );
}

#[test]
fn a_table_of_values_alone_is_still_aligned() {
    in_style_of_biome(
        "a.js",
        "test.each`\na | b\n${10} | ${2}\n${3}|${/* in */ 4}\n`('adds', () => {})\ntest.each`\na\n${1} x\n`('b', () => {})\n",
        "test.each`\n  a     | b\n  ${10} | ${2}\n  ${3}  | ${/* in */ 4}\n`(\"adds\", () => {});\ntest.each`\na\n${1} x\n`(\"b\", () => {});\n",
    );
}

#[test]
fn a_comment_between_the_tag_and_its_table_is_named() {
    refused(
        "a.js",
        "let a\n\ntest.each\n// über x\n`a | b\n${1} | ${2}`('x', () => {});\n",
        "would lose the comment `// über x` on line 4",
    );
}

#[test]
fn the_comment_that_cannot_be_kept_is_the_one_named() {
    refused(
        "a.ts",
        "import { a } /* x */ from 'a';\ntype A = 'b' | - /* y */ 1;\n",
        "would lose the comment `/* y */` on line 2",
    );
}

#[test]
fn a_comment_that_would_become_text_is_named() {
    for (name, before, reason) in [
        (
            "a.js",
            "a = b\n// x\n`c ${d}`;\n",
            "comment `// x` on line 2",
        ),
        (
            "a.js",
            "a = b\n/* x */\n`c`;\n",
            "comment `/* x */` on line 2",
        ),
        (
            "a.js",
            "a = b\n  /* x */ `c`;\n",
            "comment `/* x */` on line 2",
        ),
        (
            "a.jsx",
            "a = <b c // x\n:d=\"e\">f</b>;\n",
            "comment `// x` on line 1",
        ),
        (
            "a.jsx",
            "a = <b c: // x\nd=\"e\">f</b>;\n",
            "comment `// x` on line 1",
        ),
    ] {
        refused(name, before, reason);
    }
}

#[test]
fn a_comment_behind_the_minus_of_a_type_is_named() {
    refused(
        "a.ts",
        "type A = 'b' | - /* x */ 1 | null;\n",
        "would lose the comment `/* x */` on line 1",
    );
    refused(
        "a.ts",
        "/* x */\r\nlet a;\r\ntype A = 'b' | - /*\r\n * the words\r\n */ 1;\r\n",
        "would lose the comment `* the words` on line 3",
    );
}

#[test]
fn of_two_equal_comments_the_lost_one_is_missed() {
    let before = "let b /* x */ = 1;\ntype A = 'b' | - /* x */ 1;\n";
    refused("a.ts", before, "would lose the comment `/* x */` on line");
}

#[test]
fn a_comment_in_an_old_filter_is_named() {
    for before in [
        "a {\n  filter: progid:DXImageTransform.Microsoft.\n  /* x */\n  /* y */\n  gradient(startColorstr='#1');\n}\n",
        "a {\n  filter: progid:DXImageTransform.Microsoft.gradient\n  /* x */\n  /* y */\n  (startColorstr='#1');\n}\n",
    ] {
        refused("a.css", before, "would lose the comment `/* ");
    }
}

#[test]
fn a_script_in_a_page_is_named_with_the_line_of_the_page() {
    let biome = "{\"html\":{\"formatter\":{\"enabled\":false}}}\n";
    for (name, before) in [
        (
            "a.vue",
            "<script lang=\"ts\">\n\ntype A = 'b' | - /* x */ 1 | null\n</script>\n",
        ),
        (
            "a.svelte",
            "<script lang=\"ts\">\n\ntype A = 'b' | - /* x */ 1 | null\n</script>\n",
        ),
        ("a.astro", "---\n\ntype A = 'b' | - /* x */ 1\n---\n"),
    ] {
        let project = Project::new(&[("biome.json", biome), (name, before)]);
        project.is_refused(name, before, "would lose the comment `/* x */` on line 3");
    }
}

#[test]
fn two_comments_that_end_up_on_one_line_are_both_kept() {
    in_style_of_biome(
        "a.js",
        "f(''); // one\n\n;// two\ng();\n",
        "f(\"\"); // one // two\n\ng();\n",
    );
}

#[test]
fn healthy_files_are_never_refused() {
    let script = "#!/usr/bin/env node\n/*\n   one\n      two\n*/\nconst a = [ /* x */ 1, // y\n  /* x */ 2 ]  // y\nlet b = 'http://a.b/*', c = `/* ${ /* z */ `// ${1}` } */`\n/**\n* doc é\n  */\nfunction f() {} //\n";
    let jsx = "const a = <b>{/* x */}{/* x */} // no comment\n{ // y\n}</b>\n";
    let styles =
        "/* a */\n@import url(http://a.b/c.css);\na{b:url( //x.y/z ) /* c */;/*\n     d\n  e */}\n";
    let graph = "# a\n{ a(b: \"#c\") # d\n}\n";
    let json = "{ // a\n\"b\":\"http://c\", /* d */\n\"e\": 1 }\n";
    let plain = [
        ("a.js", script),
        ("a.jsx", jsx),
        ("a.css", styles),
        ("a.graphql", graph),
        ("a.jsonc", json),
    ];
    for end in ["\n", "\r\n", "\r"] {
        let with_ends = plain.map(|(name, text)| (name, text.replace('\n', end)));
        for (name, text) in &with_ends {
            let project = Project::biome(&[(name, text)]);
            let (code, said) = project.run(&["fmt"]);
            assert_eq!(code, Some(0), "{name} {end:?} {said}");
            assert_ne!(&project.read(name), text, "{name}");
            let (code, said) = project.run(&["fmt", "--check"]);
            assert_eq!(code, Some(0), "{name} {end:?} {said}");
        }
    }
}

#[test]
fn mixed_line_ends_become_those_of_the_file_as_it_was() {
    let config = "{\"formatter\":{\"lineEnding\":\"auto\"}}\n";
    let mixed = "let a  = 1;\r\nlet b = 2;\rlet c = 3;\r\n";
    let project = Project::new(&[("biome.json", config), ("a.js", mixed)]);
    project.becomes("a.js", "let a = 1;\r\nlet b = 2;\r\nlet c = 3;\r\n");
}

#[test]
fn the_default_style_keeps_the_text_of_a_test_table() {
    let table = "`\n  a | b\n  ${1} | ${2} // the first\n  ${3}|${4}\n`";
    let plain = Project::new(&[("a.js", &format!("test.each{table}('adds', () => {{}})\n"))]);
    plain.becomes(
        "a.js",
        &format!("test.each{table}(\"adds\", () => {{}});\n"),
    );

    let pipe = "`\n  a | b\n  ${1} | ${2} x | y\n`";
    let plain = Project::new(&[("a.js", &format!("test.each{pipe}('adds', () => {{}})\n"))]);
    plain.becomes("a.js", &format!("test.each{pipe}(\"adds\", () => {{}});\n"));

    let windows = format!("test.each{table}('adds', () => {{}})\n").replace('\n', "\r\n");
    let config = ".prettierrc.json";
    let project = Project::new(&[(config, "{\"endOfLine\":\"auto\"}\n"), ("a.js", &windows)]);
    let expected = format!("test.each{table}(\"adds\", () => {{}});\n").replace('\n', "\r\n");
    project.becomes("a.js", &expected);
}

#[test]
fn a_table_keeps_its_text_when_delimiters_get_spaces() {
    let config = "{\"javascript\":{\"formatter\":{\"delimiterSpacing\":true}}}\n";
    let table = "test.each`\na | b\n${ 1 } | ${ 2 } // the first\n`";
    let source = format!("{table}('adds', () => {{}})\nimport {{ a }} /* x */ from 'a'\n");
    let project = Project::new(&[("biome.json", config), ("a.js", &source)]);
    let expected =
        format!("{table}( \"adds\", () => {{}} );\nimport {{ a }} /* x */ from \"a\";\n");
    project.becomes("a.js", &expected);
}

#[test]
fn code_that_would_end_up_in_a_comment_is_named() {
    for comment in ["// c", "// it's c"] {
        refused(
            "a.js",
            &format!("debugger {comment}\n;\n"),
            &format!("would lose the comment `{comment}` on line 1"),
        );
    }
}

#[test]
fn many_comments_on_one_line_are_compared_in_time() {
    let source = format!("a  {{\n{}b: c;\n}}\n", "/*a*/".repeat(60_000));
    let project = Project::biome(&[("a.css", &source)]);
    let start = std::time::Instant::now();
    let (code, said) = project.run(&["fmt"]);
    assert_eq!(code, Some(0), "{said}");
    assert!(start.elapsed().as_secs() < 30, "{:?}", start.elapsed());
}
