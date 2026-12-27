use crate::tools::MARK;

pub(crate) struct Sample {
    pub(crate) language: &'static str,
    pub(crate) file: &'static str,
    pub(crate) lint: Option<&'static str>,
    pub(crate) fmt: Option<&'static str>,
    open: &'static str,
    good: &'static str,
    comment: (&'static str, &'static str),
    lint_fault: &'static str,
    fmt_fault: &'static str,
    broken: &'static str,
}

pub(crate) fn secret() -> String {
    ["ghp_", "k3J9xQ2mR7vT4wZ8pL1nB6cY5dF0hG2sA9eU"].concat()
}

impl Sample {
    pub(crate) fn good(&self) -> String {
        format!("{}{}", self.open, self.good)
    }

    pub(crate) fn bad(&self) -> String {
        self.with(&format!("{} {MARK} recieve ", secret()))
    }

    pub(crate) fn marked(&self) -> String {
        let (before, after) = self.comment;
        format!("{}{before}{MARK}{after}\n{}", self.open, self.good)
    }

    pub(crate) fn unformatted(&self) -> String {
        format!("{}{}{}", self.open, self.good, self.fmt_fault)
    }

    pub(crate) fn with(&self, words: &str) -> String {
        let (before, after) = self.comment;
        format!(
            "{}{before}{words}{after}\n{}{}{}",
            self.open, self.good, self.lint_fault, self.fmt_fault
        )
    }

    pub(crate) fn broken(&self) -> String {
        format!("{}{}{}", self.open, self.good, self.broken)
    }
}

macro_rules! sample {
    ($language:literal, $file:literal, $lint:expr, $fmt:expr, $open:literal, $good:literal,
     $before:literal .. $after:literal, $lint_fault:literal, $fmt_fault:literal, $broken:literal) => {
        Sample {
            language: $language,
            file: $file,
            lint: $lint,
            fmt: $fmt,
            open: $open,
            good: $good,
            comment: ($before, $after),
            lint_fault: $lint_fault,
            fmt_fault: $fmt_fault,
            broken: $broken,
        }
    };
}

pub(crate) const SAMPLES: &[Sample] = &[
    sample!(
        "Python",
        "python.py",
        Some("ruff"),
        Some("ruff"),
        "",
        "X = 1\n",
        "# ".."",
        "import os\n",
        "Y  =  2\n",
        "def f(:\n"
    ),
    sample!(
        "JavaScript",
        "script.js",
        Some("oxlint"),
        Some("oxc"),
        "",
        "export const a = 1;\n",
        "// ".."",
        "debugger;\n",
        "export  const b = 2\n",
        "const c = ;\n"
    ),
    sample!(
        "JSX",
        "view.jsx",
        Some("oxlint"),
        Some("oxc"),
        "",
        "export const a = <b />;\n",
        "// ".."",
        "debugger;\n",
        "export  const b = 2\n",
        "const c = <d>;\n"
    ),
    sample!(
        "TypeScript",
        "typed.ts",
        Some("oxlint"),
        Some("oxc"),
        "",
        "export const a = 1;\n",
        "// ".."",
        "debugger;\n",
        "export  const b = 2\n",
        "const c: = 1;\n"
    ),
    sample!(
        "TSX",
        "typedview.tsx",
        Some("oxlint"),
        Some("oxc"),
        "",
        "export const a = <b />;\n",
        "// ".."",
        "debugger;\n",
        "export  const b = 2\n",
        "const c = <d>;\n"
    ),
    sample!(
        "Vue",
        "part.vue",
        Some("oxlint"),
        Some("oxc"),
        "",
        "<template>\n  <p>a</p>\n</template>\n",
        "<!-- ".." -->",
        "<script>\ndebugger;\n</script>\n",
        "<style>\na{color:red}\n</style>\n",
        "<script>\nconst b = ;\n</script>\n"
    ),
    sample!(
        "Svelte",
        "part.svelte",
        Some("oxlint"),
        Some("oxc"),
        "",
        "<p>a</p>\n",
        "<!-- ".." -->",
        "<script>\ndebugger;\n</script>\n",
        "<style>\np{color:red}\n</style>\n",
        "<script>\nconst b = ;\n</script>\n"
    ),
    sample!(
        "Astro",
        "part.astro",
        Some("oxlint"),
        Some("oxc"),
        "",
        "<p>a</p>\n",
        "<!-- ".." -->",
        "<script>\ndebugger;\n</script>\n",
        "<style>\np{color:red}\n</style>\n",
        "<script>\nconst b = ;\n</script>\n"
    ),
    sample!(
        "HTML",
        "page.html",
        None,
        Some("oxc"),
        "",
        "<p>a</p>\n",
        "<!-- ".." -->",
        "",
        "<p   class='b'>b</p>\n",
        "<p a=\"b</p>\n"
    ),
    sample!(
        "CSS",
        "style.css",
        None,
        Some("oxc"),
        "",
        "a {\n  color: red;\n}\n",
        "/* ".." */",
        "",
        "b{color:red}\n",
        "b { color: \n"
    ),
    sample!(
        "SCSS",
        "style.scss",
        None,
        Some("oxc"),
        "",
        "a {\n  color: red;\n}\n",
        "/* ".." */",
        "",
        "b{color:red}\n",
        "b { color: \n"
    ),
    sample!(
        "Less",
        "style.less",
        None,
        Some("oxc"),
        "",
        "a {\n  color: red;\n}\n",
        "/* ".." */",
        "",
        "b{color:red}\n",
        "b { color: \n"
    ),
    sample!(
        "JSON",
        "data.json",
        None,
        Some("oxc"),
        "",
        "{ \"a\": 1 }\n",
        "".."",
        "",
        "",
        "{ \"b\": }\n"
    ),
    sample!(
        "JSON with comments",
        "data.jsonc",
        None,
        Some("oxc"),
        "",
        "{ \"a\": 1 }\n",
        "// ".."",
        "",
        "\n\n\n",
        "{ \"b\": }\n"
    ),
    sample!(
        "YAML",
        "data.yaml",
        None,
        Some("oxc"),
        "",
        "a: 1\n",
        "# ".."",
        "",
        "b:    2\n",
        "b: [1\n"
    ),
    sample!(
        "TOML",
        "data.toml",
        None,
        Some("oxc"),
        "",
        "a = 1\n",
        "# ".."",
        "",
        "b   =   2\n",
        "b = \n"
    ),
    sample!(
        "Markdown",
        "text.md",
        Some("lychee"),
        Some("oxc"),
        "# T\n\n",
        "a\n",
        "<!-- ".." -->",
        "",
        "\n\n\n*  b\n",
        ""
    ),
    sample!(
        "MDX",
        "text.mdx",
        Some("lychee"),
        Some("oxc"),
        "# T\n\n",
        "a\n",
        "{/* ".." */}",
        "",
        "\n\n\n*  b\n",
        "\n<A\n"
    ),
    sample!(
        "GraphQL",
        "query.graphql",
        None,
        Some("oxc"),
        "",
        "type A {\n  a: Int\n}\n",
        "# ".."",
        "",
        "type B{b:Int}\n",
        "type B {\n"
    ),
    sample!(
        "SQL",
        "query.sql",
        Some("sqruff"),
        Some("sqruff"),
        "",
        "select a from b;\n",
        "-- ".."",
        "SELECT a from b;\n",
        "select   a from   b;\n",
        "select from where ((;\n"
    ),
    sample!(
        "Shell",
        "run.sh",
        Some("shellcheck"),
        Some("shfmt"),
        "#!/bin/sh\n",
        "echo a\n",
        "# ".."",
        "",
        "  echo b\n",
        "if true; then\n"
    ),
    sample!(
        "Dockerfile",
        "Dockerfile",
        Some("hadolint"),
        None,
        "",
        "FROM debian:12\n",
        "# ".."",
        "FROM debian\nRUN cd /a\n",
        "",
        "FORM (\n"
    ),
    sample!(
        "GitHub workflow",
        ".github/workflows/flow.yml",
        Some("actionlint"),
        Some("oxc"),
        "on: push\n",
        "jobs:\n  a:\n    runs-on: ubuntu-latest\n    steps:\n      - run: echo a\n",
        "# ".."",
        "  b:\n    runs-on: ubuntu-latest\n    needs: gone\n    steps:\n      - run: echo b\n",
        "env:    { A: b }\n",
        "  b: [\n"
    ),
    sample!(
        "Go",
        "go/main.go",
        Some("go vet"),
        Some("gofmt"),
        "package main\n\n",
        "func main() {\n}\n",
        "// ".."",
        "",
        "\nvar   B = 1\n",
        "func F( {\n"
    ),
    sample!(
        "Rust",
        "rust/src/main.rs",
        Some("clippy"),
        Some("rustfmt"),
        "",
        "fn main() {}\n",
        "// ".."",
        "",
        "fn  b( ) {}\n",
        "fn b( {\n"
    ),
    sample!(
        "Java",
        "Main.java",
        Some("checkstyle"),
        Some("google-java-format"),
        "",
        "class Main {}\n",
        "// ".."",
        "",
        "  class B {}\n",
        "class B {\n"
    ),
    sample!(
        "Java",
        "java/Own.java",
        Some("java"),
        None,
        "",
        "class Own {}\n",
        "// ".."",
        "class own_part {}\n",
        "",
        "class B {\n"
    ),
    sample!(
        "Java",
        "pmd/Other.java",
        Some("pmd"),
        None,
        "",
        "class Other {}\n",
        "// ".."",
        "",
        "",
        "class B {\n"
    ),
    sample!(
        "Kotlin",
        "Main.kt",
        Some("ktlint"),
        Some("ktlint"),
        "",
        "val a = 1\n",
        "// ".."",
        "",
        "val  b=1\n",
        "fun b( {\n"
    ),
    sample!(
        "Swift",
        "main.swift",
        Some("swiftlint"),
        Some("swift-format"),
        "",
        "let size = 1\n",
        "// ".."",
        "let base = other as! Int\n",
        "let  other=1\n",
        "func b( {\n"
    ),
    sample!(
        "C",
        "main.c",
        Some("clang-tidy"),
        Some("clang-format"),
        "",
        "int a;\n",
        "// ".."",
        "",
        "int   b ;\n",
        "int b( {\n"
    ),
    sample!(
        "C++",
        "main.cpp",
        Some("clang-tidy"),
        Some("clang-format"),
        "",
        "int a;\n",
        "// ".."",
        "",
        "int   b ;\n",
        "int b( {\n"
    ),
    sample!(
        "PHP",
        "index.php",
        Some("mago"),
        Some("mago"),
        "<?php\n\n",
        "$a = 1;\n",
        "// ".."",
        "",
        "$b   =   2;\n",
        "function b( {\n"
    ),
    sample!(
        "Ruby",
        "main.rb",
        Some("rubocop"),
        Some("rubocop"),
        "# frozen_string_literal: true\n\n",
        "puts 1\n",
        "# ".."",
        "a = 1\n",
        "puts   2\n",
        "def b(\n"
    ),
    sample!(
        "Dart",
        "lib/part.dart",
        Some("dart"),
        Some("dart format"),
        "",
        "int a = 1;\n",
        "// ".."",
        "",
        "int   b = 1;\n",
        "void b( {\n"
    ),
    sample!(
        "Terraform",
        "infra/main.tf",
        Some("tflint"),
        Some("terraform fmt"),
        "",
        "terraform {\n  required_version = \">= 1.0\"\n}\n",
        "# ".."",
        "variable \"unused\" {}\n",
        "locals {\n b   = 1\n}\n",
        "locals {\n"
    ),
    sample!(
        "Protocol Buffers",
        "part/v1/part.proto",
        Some("buf"),
        Some("buf format"),
        "syntax = \"proto3\";\n\npackage part.v1;\n\n",
        "message A {}\n",
        "// ".."",
        "message b {}\n",
        "message   C {}\n",
        "message {\n"
    ),
];

pub(crate) const OWN_PMD_RULE: &str = r#"<?xml version="1.0"?>
<ruleset name="own" xmlns="http://pmd.sourceforge.net/ruleset/2.0.0">
  <description>Own rules</description>
  <rule name="OwnRule" language="java" message="A method"
    class="net.sourceforge.pmd.lang.rule.xpath.XPathRule">
    <priority>3</priority>
    <properties>
      <property name="xpath"><value>//MethodDeclaration</value></property>
    </properties>
  </rule>
</ruleset>
"#;

const OWN_CHECKSTYLE_OPTION: &str = r#"<?xml version="1.0"?>
<!DOCTYPE module PUBLIC "-//Checkstyle//DTD Checkstyle Configuration 1.3//EN"
  "https://checkstyle.org/dtds/configuration_1_3.dtd">
<module name="Checker">
  <module name="TreeWalker">
    <module name="JavadocMethod">
      <property name="violateExecutionOnNonTightHtml" value="true"/>
    </module>
  </module>
</module>
"#;

const CHECKSTYLE_OF_RASP: &str = r#"<?xml version="1.0"?>
<!DOCTYPE module PUBLIC "-//Checkstyle//DTD Checkstyle Configuration 1.3//EN"
  "https://checkstyle.org/dtds/configuration_1_3.dtd">
<module name="Checker">
  <module name="TreeWalker">
    <module name="TypeName"/>
  </module>
</module>
"#;

pub(crate) const BESIDE: &[(&str, &str)] = &[
    ("go/go.mod", "module example.com/app\n\ngo 1.21\n"),
    (
        "rust/Cargo.toml",
        "[package]\nname = \"part\"\nversion = \"0.1.0\"\nedition = \"2024\"\n",
    ),
    (
        "rust/Cargo.lock",
        "version = 4\n\n[[package]]\nname = \"part\"\nversion = \"0.1.0\"\n",
    ),
    ("pmd/rasp.toml", "[lint.java]\nengine = \"pmd\"\n"),
    ("pmd/pmd.xml", OWN_PMD_RULE),
    ("checkstyle.xml", OWN_CHECKSTYLE_OPTION),
    ("java/checkstyle.xml", CHECKSTYLE_OF_RASP),
    (".sqruff", "[sqruff]\ndialect = ansi\n"),
    ("pubspec.yaml", "name: part\nenvironment:\n  sdk: ^3.0.0\n"),
    (
        "infra/.tflint.hcl",
        "plugin \"aws\" {\n  enabled = true\n}\n",
    ),
];
