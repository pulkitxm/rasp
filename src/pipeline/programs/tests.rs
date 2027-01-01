use super::{PROGRAMS, STARTS, may_start_programs, programs_in};

fn found(name: &str, text: &str) -> Vec<&'static str> {
    programs_in(name, text.as_bytes()).into_iter().collect()
}

#[test]
fn the_programs_are_sorted_for_the_search() {
    assert!(PROGRAMS.is_sorted());
    assert!(STARTS.is_sorted());
}

#[test]
fn a_program_is_seen_as_a_whole_word_of_a_script() {
    let line = "cd x && node a.js | php -r 1";
    assert_eq!(found("a.sh", line), ["node", "php"]);
    let line = "sudo clang++ a.cc && c++ b";
    assert_eq!(found("ci/build", line), ["c++", "cc", "clang++"]);
    let line = "\"dev\": \"cross-env A=1 bunx --bun vite\"";
    assert_eq!(found("package.json", line), ["bunx"]);
    assert_eq!(found("a.yml", "- run: go test"), ["go"]);
    assert_eq!(found("a.sh", "node_modules gopher cargo_x"), [""; 0]);
}

#[test]
fn a_program_is_seen_in_code_where_a_string_or_a_command_starts() {
    for line in [
        "spawn('go', ['run'])",
        "exec(\"go build\")",
        "$`go build`",
        "  go build -o x",
        "exec('cd x && go build')",
        "exec('/usr/local/bin/go')",
        "#!/usr/bin/env go",
        "//go:generate go",
    ] {
        assert!(found("a.ts", line).contains(&"go"), "{line}");
    }
    for line in [
        "throw new Error('please go back')",
        "go();",
        "const go = 1;",
        "let a = b; // go on",
        "// go on",
        "* go on",
        "import a from './lib/go'",
        "x || go === 1",
    ] {
        assert_eq!(found("a.ts", line), [""; 0], "{line}");
    }
}

#[test]
fn every_program_is_found_in_scripts_and_in_code() {
    for program in PROGRAMS {
        assert_eq!(found("a.sh", &format!("x\n{program}\n")), [program]);
        for line in [
            format!("spawn('{program}')"),
            format!("a; {program} b"),
            format!("  {program} b"),
            format!("let a = 1;\nx(`/opt/a-b/{program}`)"),
            format!("run sudo {program} b"),
            format!("a && {program} -b | c"),
            format!("$({program} b)"),
        ] {
            assert_eq!(found("a.ts", &line), [program], "{line}");
        }
        for line in [format!("'x{program}'"), format!("'{program}x'")] {
            assert!(!found("a.ts", &line).contains(&program), "{line}");
        }
    }
}

#[test]
fn every_line_counts_for_itself() {
    let text = "// go on\n\nspawn('go')\n  npm run a\nlet a = npm;\nexec(`php a`)";
    assert_eq!(found("a.ts", text), ["go", "npm", "php"]);
    assert_eq!(found("a.ts", ""), [""; 0]);
}

#[test]
fn a_very_long_line_is_read_in_proportion_to_its_length() {
    let started = std::time::Instant::now();
    let text = "/go/go".repeat(200_000);
    assert!(found("a.ts", &text).contains(&"go"));
    assert!(started.elapsed() < std::time::Duration::from_secs(20));
}

#[test]
fn a_comment_line_of_a_script_starts_nothing() {
    assert_eq!(found("a.sh", "# ruby\n#!/bin/sh\nphp a\n"), ["php"]);
    assert_eq!(found("a", "#!/usr/bin/env node\n"), ["node"]);
}

#[test]
fn prose_and_data_start_nothing() {
    for name in [
        ".env.local",
        "README.md",
        "docs/a.mdx",
        "LICENSE",
        "LICENSE-MIT",
        "data/a.json",
        "package-lock.json",
        "pnpm-lock.yaml",
        "yarn.lock",
        "rasp.toml",
    ] {
        assert!(!may_start_programs(name), "{name}");
    }
    for name in [
        "package.json",
        "a/composer.json",
        "Makefile",
        "gradlew",
        ".husky/pre-commit",
        "a.ts",
        "a.yml",
        "mise.toml",
        "build.xml",
    ] {
        assert!(may_start_programs(name), "{name}");
    }
}
