use super::{BROWSERS, NAMED_IN_CODE, PROGRAMS, STARTS, Tool, may_start_programs, programs_in};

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

#[test]
fn a_file_that_drives_a_browser_brings_the_installed_ones() {
    for (driver, programs) in NAMED_IN_CODE {
        for before in ["", " ", "  ", "   "] {
            let line = format!("{before}x.{}();", driver.to_uppercase());
            assert_eq!(found("a.ts", &line), programs, "{driver}");
        }
    }
    for (name, text) in [
        ("film.spec.ts", "import { test } from '@playwright/test';"),
        ("film.py", "from selenium import webdriver"),
        ("film.sh", "/usr/bin/google-chrome --headless a.html"),
        (
            "package.json",
            "{\"scripts\": {\"test\": \"playwright test\"}}",
        ),
        (
            "package.json",
            "{\"scripts\": {\n\"playwright\": \"playwright test\"}}",
        ),
    ] {
        assert!(found(name, text).contains(&BROWSERS), "{name}: {text}");
    }
    for (name, text) in [
        ("a.ts", "// playwright and puppeteer\nconst browser = 1;"),
        ("a.sh", "# playwright test\n"),
        (
            "package.json",
            "{\"devDependencies\": {\"playwright\": \"^1.60.0\"}}",
        ),
        ("package.json", "{\"@playwright/test\" : \"1.60.0\"}"),
    ] {
        assert_eq!(found(name, text), [""; 0], "{name}: {text}");
    }
}

#[test]
fn a_very_long_comment_is_read_in_proportion_to_its_length() {
    let started = std::time::Instant::now();
    let text = format!("// {}", "playwright ".repeat(200_000));
    assert_eq!(found("a.ts", &text), [""; 0]);
    assert!(started.elapsed() < std::time::Duration::from_secs(20));
}

#[test]
fn a_library_that_starts_a_program_brings_it() {
    for (name, text, programs) in [
        (
            "a.ts",
            "import cut from 'fluent-ffmpeg';",
            ["ffmpeg", "ffprobe"],
        ),
        ("a.py", "import ffmpeg", ["ffmpeg", "ffprobe"]),
        (
            "a.py",
            "from pydub import AudioSegment",
            ["ffmpeg", "ffprobe"],
        ),
        (
            "a.rb",
            "MiniMagick::Image.open(\"a\")",
            ["convert", "magick"],
        ),
    ] {
        assert_eq!(found(name, text), programs, "{name}: {text}");
    }
}

#[test]
fn a_sentence_and_a_list_of_browsers_start_nothing() {
    for text in [
        "it('convert valid values', () => {",
        "mark('convert shapes to a bookmark')",
        "stub('chrome >= 90 and chrome <= 90')",
        "[\"firefox 99\", \"chromium version\"]",
    ] {
        assert_eq!(found("a.ts", text), [""; 0], "{text}");
    }
    let list = "chrome >= 90\nfirefox 99\nlast 3 firefox versions\n";
    assert_eq!(found(".browserslistrc", list), [""; 0]);
    for text in [
        "spawn('convert', [a, b])",
        "exec('convert ' + a)",
        "exec(`convert ${a} ${b}`)",
        "exec('convert a.png b.webp')",
        "exec('convert png:a b')",
        "  convert a b",
    ] {
        assert_eq!(found("a.ts", text), ["convert"], "{text}");
    }
    for text in ["firefox --headless", "firefox a.html", "firefox"] {
        assert_eq!(found("a.sh", text), ["firefox"], "{text}");
    }
}

#[test]
fn only_what_was_missing_before_is_brought() {
    let tool = |seen: &str, parts: &[&str]| Tool {
        parts: parts.iter().map(|part| part.as_bytes().to_vec()).collect(),
        ..Tool::holding(seen)
    };
    for (before, after, is_brought) in [
        (tool("", &[]), tool("1", &[]), true),
        (tool("", &[]), tool("1", &["tea"]), true),
        (tool("", &["tea"]), tool("", &["leaves", "tea"]), true),
        (tool("1", &["tea"]), tool("1", &["leaves", "tea"]), true),
        (tool("1", &[]), tool("1", &[]), false),
        (tool("", &[]), tool("", &[]), false),
        (tool("1", &[]), tool("2", &[]), false),
        (tool("1", &[]), tool("2", &["tea"]), false),
        (tool("1", &[]), tool("", &[]), false),
        (tool("1", &["tea 1"]), tool("1", &["tea 2"]), false),
        (tool("", &["tea 1"]), tool("", &["tea 2"]), false),
    ] {
        assert_eq!(before.grew_into(&after), is_brought, "{before:?} {after:?}");
    }
}
