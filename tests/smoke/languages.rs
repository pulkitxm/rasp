#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Level {
    Error,
    Warn,
}

pub(crate) struct Language {
    pub(crate) name: &'static str,
    pub(crate) support: &'static [(&'static str, &'static str)],
    pub(crate) messy: (&'static str, &'static str),
    pub(crate) clean: (&'static str, &'static str),
    pub(crate) broken: Option<Broken>,
    pub(crate) formatted: bool,
    pub(crate) planted: Option<(&'static str, Level)>,
    pub(crate) fixed: bool,
}

pub(crate) struct Broken {
    pub(crate) files: &'static [(&'static str, &'static str)],
    pub(crate) named: &'static str,
    pub(crate) caught_by: &'static [&'static str],
    pub(crate) told_by_fmt: bool,
}

const EVERY: &[&str] = &["fmt --check", "fmt", "lint"];
const FORMATTER: &[&str] = &["fmt --check", "fmt"];

const fn plain(name: &'static str) -> Language {
    Language {
        name,
        support: &[],
        messy: ("", ""),
        clean: ("", ""),
        broken: None,
        formatted: true,
        planted: None,
        fixed: false,
    }
}

const fn broken(
    files: &'static [(&'static str, &'static str)],
    caught_by: &'static [&'static str],
) -> Option<Broken> {
    let [(named, _), ..] = files else {
        return None;
    };
    Some(Broken {
        files,
        named,
        caught_by,
        told_by_fmt: false,
    })
}

const fn component(files: &'static [(&'static str, &'static str)]) -> Option<Broken> {
    let [(named, _), ..] = files else {
        return None;
    };
    Some(Broken {
        files,
        named,
        caught_by: &["lint"],
        told_by_fmt: true,
    })
}

const REACT: &[(&str, &str)] = &[(
    "package.json",
    "{\n  \"name\": \"cart\",\n  \"private\": true,\n  \"dependencies\": {\n    \"react\": \"19.0.0\"\n  }\n}\n",
)];

const NEXT: &[(&str, &str)] = &[
    (
        "package.json",
        "{\n  \"name\": \"shop\",\n  \"private\": true,\n  \"dependencies\": {\n    \"next\": \"16.0.0\",\n    \"react\": \"19.0.0\"\n  }\n}\n",
    ),
    (
        "app/layout.tsx",
        "export default function Layout({ children }: { children: React.ReactNode }) {\n  return (\n    <html lang=\"en\">\n      <body>{children}</body>\n    </html>\n  );\n}\n",
    ),
];

const CARGO: &str = "[package]\nname = \"cart\"\nversion = \"0.1.0\"\nedition = \"2024\"\n";

pub(crate) const LANGUAGES: &[Language] = &[
    Language {
        messy: (
            "shop/cart.py",
            "import os\n\n\ndef total( prices ):\n    return sum( prices )\n",
        ),
        clean: (
            "shop/clean.py",
            "def total(prices):\n    return sum(prices)\n",
        ),
        broken: broken(&[("shop/broken.py", "def total(:\n")], EVERY),
        planted: Some(("ruff/F401", Level::Error)),
        fixed: true,
        ..plain("python")
    },
    Language {
        messy: (
            "src/cart.js",
            "function total( prices ) {\n  return prices.length\n}\nexport { total as total }\n",
        ),
        clean: (
            "src/clean.js",
            "export function total(prices) {\n  return prices.length;\n}\n",
        ),
        broken: broken(&[("src/broken.js", "export function total( {\n")], EVERY),
        planted: Some(("oxlint/eslint/no-useless-rename", Level::Warn)),
        fixed: true,
        ..plain("javascript")
    },
    Language {
        messy: ("src/cart.ts", "export const size : number = 1\ndebugger\n"),
        clean: ("src/clean.ts", "export const size: number = 1;\n"),
        broken: broken(&[("src/broken.ts", "export const size: = ;\n")], EVERY),
        planted: Some(("oxlint/eslint/no-debugger", Level::Warn)),
        ..plain("typescript")
    },
    Language {
        support: REACT,
        messy: (
            "src/Cart.tsx",
            "export function Cart( ) {\n  debugger\n  return <p   title=\"cart\">Cart</p>\n}\n",
        ),
        clean: (
            "src/Clean.tsx",
            "export function Clean() {\n  return <p title=\"clean\">Clean</p>;\n}\n",
        ),
        broken: broken(
            &[(
                "src/Broken.tsx",
                "export function Broken() { return <p>; }\n",
            )],
            EVERY,
        ),
        planted: Some(("oxlint/eslint/no-debugger", Level::Warn)),
        ..plain("react")
    },
    Language {
        support: NEXT,
        messy: (
            "app/page.tsx",
            "export default function Page( ) {\n  debugger\n  return <main   id=\"shop\">Shop</main>\n}\n",
        ),
        clean: (
            "app/cart/page.tsx",
            "export default function Page() {\n  return <main id=\"cart\">Cart</main>;\n}\n",
        ),
        broken: broken(
            &[(
                "app/broken/page.tsx",
                "export default function Page() { return <main>; }\n",
            )],
            EVERY,
        ),
        planted: Some(("oxlint/eslint/no-debugger", Level::Warn)),
        ..plain("next")
    },
    Language {
        support: &[("Cargo.toml", CARGO)],
        messy: (
            "src/lib.rs",
            "pub mod clean;\n\npub fn is_big( size: usize ) -> bool {\n    return size > 3;\n}\n",
        ),
        clean: ("src/clean.rs", "pub const fn size() -> usize {\n    1\n}\n"),
        broken: broken(
            &[
                ("src/broken.rs", "pub fn size( -> {\n"),
                ("src/lib.rs", "pub mod broken;\n"),
            ],
            EVERY,
        ),
        planted: Some(("clippy/needless_return", Level::Warn)),
        fixed: true,
        ..plain("rust")
    },
    Language {
        support: &[("go.mod", "module example.com/cart\n\ngo 1.22\n")],
        messy: (
            "main.go",
            "package main\n\nimport \"fmt\"\n\nfunc main() {\n  fmt.Println( size() )\n  return\n  fmt.Println(\"never\")\n}\n",
        ),
        clean: (
            "clean.go",
            "package main\n\nfunc size() int {\n\treturn 1\n}\n",
        ),
        broken: broken(&[("broken.go", "package main\n\nfunc size( {\n")], EVERY),
        planted: Some(("govet/unreachable", Level::Error)),
        ..plain("go")
    },
    Language {
        support: &[(
            ".rubocop.yml",
            "AllCops:\n  NewCops: disable\n  TargetRubyVersion: 3.3\nLayout/EndOfLine:\n  EnforcedStyle: lf\n",
        )],
        messy: (
            "lib/cart.rb",
            "# frozen_string_literal: true\n\ndef total( prices )\n  prices.sum { |price| price.to_i }\n  raise RuntimeError, 'empty'\nend\n",
        ),
        clean: (
            "lib/clean.rb",
            "# frozen_string_literal: true\n\ndef total(prices)\n  prices.sum\nend\n",
        ),
        broken: broken(&[("lib/broken.rb", "def total(\n")], EVERY),
        planted: Some(("rubocop/Style/RedundantException", Level::Warn)),
        fixed: true,
        ..plain("ruby")
    },
    Language {
        messy: (
            "shop/Cart.java",
            "package store;\n\nclass Cart {\n  int size( ) {return 1;}\n}\n",
        ),
        clean: (
            "shop/Clean.java",
            "package shop;\n\nclass Clean {\n  int size() {\n    return 1;\n  }\n}\n",
        ),
        broken: broken(
            &[(
                "shop/Broken.java",
                "package shop;\n\nclass Broken { int size( { }\n",
            )],
            EVERY,
        ),
        planted: Some(("checkstyle/PackageDeclaration", Level::Warn)),
        ..plain("java")
    },
    Language {
        messy: (
            "shop/Cart.kt",
            "package shop\n\nimport kotlin.math.*\n\nfun size( ) :Int {\n  return 1\n}\n",
        ),
        clean: ("shop/Clean.kt", "package shop\n\nfun count(): Int = 1\n"),
        broken: broken(&[("shop/Broken.kt", "fun size( {\n")], EVERY),
        planted: Some(("ktlint/standard/no-wildcard-imports", Level::Error)),
        ..plain("kotlin")
    },
    Language {
        support: &[("pubspec.yaml", "name: cart\nenvironment:\n  sdk: ^3.5.0\n")],
        messy: (
            "lib/cart.dart",
            "int size( ) {\n  var count = 1;\n  return 1;\n}\n",
        ),
        clean: ("lib/clean.dart", "int count() => 1;\n"),
        broken: broken(&[("lib/broken.dart", "int size( {\n")], EVERY),
        planted: Some(("dart/unused_local_variable", Level::Error)),
        ..plain("dart")
    },
    Language {
        messy: ("Sources/cart.swift", "let size : Int = 1\n"),
        clean: ("Sources/clean.swift", "let count: Int = 1\n"),
        broken: broken(&[("Sources/broken.swift", "func size( {\n")], FORMATTER),
        planted: Some(("swiftlint/colon", Level::Warn)),
        fixed: true,
        ..plain("swift")
    },
    Language {
        messy: (
            "src/cart.c",
            "int size(int kind) {\n  int count=kind;\n  if( count = 1 ) return 2;\n  return count;\n}\n",
        ),
        clean: ("src/clean.c", "int size(void) { return 1; }\n"),
        broken: broken(&[("src/broken.c", "int size( {\n")], &["lint"]),
        planted: Some(("clang-tidy/clang-diagnostic-parentheses", Level::Warn)),
        ..plain("c")
    },
    Language {
        messy: (
            "bin/cart.sh",
            "#!/bin/sh\nif true; then\n   day=`date`\n   echo \"$day\"\nfi\n",
        ),
        clean: ("bin/clean.sh", "#!/bin/sh\necho \"$1\"\n"),
        broken: broken(&[("bin/broken.sh", "#!/bin/sh\nif true; then\n")], EVERY),
        planted: Some(("shellcheck/SC2006", Level::Warn)),
        fixed: true,
        ..plain("shell")
    },
    Language {
        messy: ("db/cart.sql", "SELECT a,b from  cart where a = 1\n"),
        clean: ("db/clean.sql", "SELECT a FROM cart\n"),
        broken: broken(
            &[("db/broken.sql", "select from where (\n")],
            &["fmt --check", "lint"],
        ),
        planted: Some(("sqruff/CP01", Level::Error)),
        fixed: true,
        ..plain("sql")
    },
    Language {
        messy: ("Dockerfile", "FROM debian\nRUN true\n"),
        clean: ("image/Dockerfile", "FROM debian:12\nRUN true\n"),
        broken: broken(&[("bad/Dockerfile", "BASE debian:12\n")], &["lint"]),
        formatted: false,
        planted: Some(("hadolint/DL3006", Level::Error)),
        ..plain("dockerfile")
    },
    Language {
        messy: ("deploy/cart.yaml", "cart:   1\nitems: [1,2]\n"),
        clean: ("deploy/clean.yaml", "cart: 1\nitems: [1, 2]\n"),
        broken: broken(&[("deploy/broken.yaml", "cart: [1\nitems: }\n")], FORMATTER),
        ..plain("yaml")
    },
    Language {
        messy: ("conf/cart.toml", "size   =  1\n"),
        clean: ("conf/clean.toml", "size = 1\n"),
        broken: broken(
            &[("conf/broken.toml", "size = = 1\n")],
            &["fmt --check", "fmt", "check"],
        ),
        ..plain("toml")
    },
    Language {
        messy: ("data/cart.json", "{\"size\":1,\n\"items\":[1,2]}\n"),
        clean: ("data/clean.json", "{ \"size\": 1, \"items\": [1, 2] }\n"),
        broken: broken(
            &[("data/broken.json", "{\"size\": \n")],
            &["fmt --check", "fmt", "check"],
        ),
        ..plain("json")
    },
    Language {
        messy: ("docs/cart.md", "# Cart\n*  one\n*  two\n"),
        clean: ("docs/clean.md", "# Clean\n\n- one\n- two\n"),
        ..plain("markdown")
    },
    Language {
        messy: ("src/cart.css", "a{color:red;margin:0 auto}\n"),
        clean: ("src/clean.css", "p {\n  color: blue;\n}\n"),
        broken: broken(&[("src/broken.css", "a { color: red; } }\n")], FORMATTER),
        ..plain("css")
    },
    Language {
        messy: (
            "cart.html",
            "<!doctype html><html lang=\"en\"><head><title>Shop</title></head><body><p   >Hi</p></body></html>\n",
        ),
        clean: ("clean.html", "<p>Hi</p>\n"),
        broken: broken(&[("broken.html", "<p></div>\n")], FORMATTER),
        ..plain("html")
    },
    Language {
        messy: ("cart.graphql", "type Cart{id:ID! size:Int}\n"),
        clean: ("clean.graphql", "type Item {\n  id: ID!\n}\n"),
        broken: broken(&[("broken.graphql", "type Cart {\n")], FORMATTER),
        ..plain("graphql")
    },
    Language {
        messy: (
            "src/Cart.vue",
            "<script setup>\ndebugger\nconst size=1\n</script>\n<template><p>{{size}}</p></template>\n",
        ),
        clean: ("src/Clean.vue", "<template>\n  <p>Hi</p>\n</template>\n"),
        broken: component(&[("src/Broken.vue", "<script>\nconst = ;\n</script>\n")]),
        planted: Some(("oxlint/eslint/no-debugger", Level::Warn)),
        ..plain("vue")
    },
    Language {
        messy: (
            "src/Cart.svelte",
            "<script>\ndebugger\nconst size=1\n</script>\n<p>{size}</p>\n",
        ),
        clean: ("src/Clean.svelte", "<p>Hi</p>\n"),
        broken: component(&[("src/Broken.svelte", "<script>\nconst = ;\n</script>\n")]),
        planted: Some(("oxlint/eslint/no-debugger", Level::Warn)),
        ..plain("svelte")
    },
    Language {
        messy: (
            "src/cart.php",
            "<?php\nfunction  total(array $prices): int {\n    return   count($prices);\n}\n",
        ),
        clean: (
            "src/clean.php",
            "<?php\n\ndeclare(strict_types=1);\n\nreturn 1;\n",
        ),
        broken: broken(&[("src/broken.php", "<?php\nfunction total( {\n")], EVERY),
        planted: Some(("mago/strict-types", Level::Error)),
        ..plain("php")
    },
    Language {
        messy: ("main.tf", "variable \"size\" {\ntype = string\n}\n"),
        clean: (
            "clean.tf",
            "terraform {\n  required_version = \">= 1.5\"\n}\n",
        ),
        broken: broken(&[("broken.tf", "variable \"size\" {\n")], EVERY),
        planted: Some(("tflint/terraform_unused_declarations", Level::Warn)),
        ..plain("terraform")
    },
    Language {
        messy: (
            "shop/v1/cart.proto",
            "syntax = \"proto3\";\npackage shop.v1;\nmessage cart {\nstring  id = 1;\n}\n",
        ),
        clean: (
            "shop/v1/clean.proto",
            "syntax = \"proto3\";\npackage shop.v1;\nmessage Item {\n  string id = 1;\n}\n",
        ),
        broken: broken(
            &[("shop/v1/broken.proto", "syntax = \"proto3\";\nmessage {\n")],
            EVERY,
        ),
        planted: Some(("buf/MESSAGE_PASCAL_CASE", Level::Error)),
        ..plain("protobuf")
    },
    Language {
        messy: (
            ".github/workflows/cart.yml",
            "on:   push\njobs:\n  cart:\n    runs-on: ubuntu-latest\n    steps:\n      - run: echo ${{ matrix.size }}\n",
        ),
        clean: (
            ".github/workflows/clean.yml",
            "on: push\njobs:\n  cart:\n    runs-on: ubuntu-latest\n    steps:\n      - run: echo hi\n",
        ),
        broken: broken(&[(".github/workflows/broken.yml", "on: [push\n")], EVERY),
        planted: Some(("actionlint/expression", Level::Error)),
        ..plain("actions")
    },
];
