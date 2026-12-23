use std::collections::HashSet;
use std::sync::OnceLock;

use unicode_segmentation::UnicodeSegmentation as _;

const LONGEST: usize = 400;
const SHORTEST_PART: usize = 40;

pub(crate) fn message(text: &str) -> String {
    let text = crate::redact::redact(text);
    if verbose() {
        text.trim().to_owned()
    } else {
        summary(&text)
    }
}

fn verbose() -> bool {
    static VERBOSE: OnceLock<bool> = OnceLock::new();
    *VERBOSE.get_or_init(|| std::env::args_os().any(|arg| arg == "--verbose"))
}

fn summary(text: &str) -> String {
    let all: Vec<&str> = text
        .lines()
        .filter(|line| !line.trim().is_empty())
        .collect();
    let (mut raised, lines) = traceback(&all);
    let found = lines.iter().position(|line| is_error(line));
    let error = found.unwrap_or(0);
    let mut told = lines
        .iter()
        .skip(error)
        .filter(|line| !is_noise(line))
        .copied();
    let first = if found.is_none() && !raised.is_empty() {
        None
    } else {
        told.next().or_else(|| lines.first().copied())
    };
    let Some(first) = first else {
        let Some(message) = raised.pop() else {
            return shortened(all.first().map_or("", |line| line.trim()), &[]);
        };
        raised.extend(causes(&lines));
        return shortened(&message, &raised);
    };
    let mut message = first.trim().to_owned();
    while message.ends_with(':') || message.ends_with(" imports") {
        let Some(next) = told.next() else {
            break;
        };
        message.push(' ');
        message.push_str(next.trim());
    }
    if let Some(place) = told.next().and_then(location) {
        message.push(' ');
        message.push_str(&place);
    }
    let mut causes = causes(lines.get(error..).unwrap_or_default());
    causes.append(&mut raised);
    causes.retain(|cause| !message.ends_with(cause.as_str()));
    shortened(&message, &causes)
}

const MOST_CAUSES: usize = 16;
const FIRST_CAUSES: usize = 8;

fn shortened(message: &str, causes: &[String]) -> String {
    let left_out;
    let mut parts: Vec<&str> = std::iter::once(message)
        .chain(causes.iter().map(String::as_str))
        .collect();
    let extra = causes.len().saturating_sub(MOST_CAUSES);
    if extra > 0 {
        left_out = format!("({extra} more causes, see --verbose)");
        let from = 1 + FIRST_CAUSES;
        drop(parts.splice(from..from + extra, [left_out.as_str()]));
    }
    let lengths: Vec<usize> = parts.iter().map(|part| part.chars().count()).collect();
    let separators = 2 * parts.len().saturating_sub(1);
    if lengths.iter().sum::<usize>() + separators <= LONGEST {
        return parts.join(": ");
    }
    let mut shortest_first: Vec<(usize, usize)> = lengths.into_iter().zip(0..).collect();
    shortest_first.sort_unstable();
    let mut room = LONGEST.saturating_sub(separators);
    let mut left = parts.len();
    let mut limits = vec![0; parts.len()];
    for (length, at) in shortest_first {
        let share = room.checked_div(left).unwrap_or(room);
        let limit = length.min(share.max(SHORTEST_PART));
        if let Some(slot) = limits.get_mut(at) {
            *slot = limit;
        }
        room = room.saturating_sub(limit);
        left = left.saturating_sub(1);
    }
    parts
        .iter()
        .zip(limits)
        .map(|(part, limit)| cut(part, limit))
        .collect::<Vec<_>>()
        .join(": ")
}

pub(crate) fn cut(text: &str, longest: usize) -> String {
    let mut chars = 0;
    let past = text.grapheme_indices(true).find(|(_, cluster)| {
        chars += cluster.chars().count();
        chars > longest
    });
    past.and_then(|(end, _)| text.get(..end))
        .map_or_else(|| text.to_owned(), |start| format!("{start}..."))
}

fn traceback<'a>(lines: &[&'a str]) -> (Vec<String>, Vec<&'a str>) {
    fn inside(line: &str) -> &str {
        line.trim_start().strip_prefix("| ").unwrap_or(line)
    }
    let indent = |line: &str| line.len() - line.trim_start().len();
    let mut raised: Vec<String> = Vec::new();
    let mut rest = Vec::new();
    let mut frames: Option<(usize, &str, &str)> = None;
    let mut left = lines.iter();
    while let Some(line) = left.next() {
        let inner = inside(line);
        if let Some((file, number)) = frame(inner) {
            frames = Some((indent(inner), file, number));
            continue;
        }
        if [
            "Traceback (most recent call last)",
            "During handling of the above exception",
            "The above exception was the direct cause",
        ]
        .iter()
        .any(|start| inner.trim_start().starts_with(start))
        {
            continue;
        }
        let Some((depth, file, number)) = frames else {
            rest.push(*line);
            continue;
        };
        if indent(inner) >= depth {
            continue;
        }
        frames = None;
        let mut told = inner.trim().to_owned();
        if told.ends_with(':')
            && let Some(next) = left.next()
        {
            told.push(' ');
            told.push_str(inside(next).trim());
        }
        if left
            .clone()
            .next()
            .is_some_and(|next| inside(next).starts_with("  in \""))
        {
            for next in left.by_ref().take(3) {
                told.push(' ');
                told.push_str(inside(next).trim());
            }
        }
        if ["SyntaxError", "IndentationError", "TabError"]
            .iter()
            .any(|kind| told.starts_with(kind))
        {
            told = format!("{told} at {file}:{number}");
        }
        raised.push(told);
    }
    let mut seen = HashSet::new();
    raised.reverse();
    raised.retain(|told| seen.insert(told.clone()));
    raised.reverse();
    (raised, rest)
}

fn frame(line: &str) -> Option<(&str, &str)> {
    if !line.starts_with(char::is_whitespace) {
        return None;
    }
    let (file, rest) = line
        .trim_start()
        .strip_prefix("File \"")?
        .split_once("\", line ")?;
    Some((file, rest.split(',').next()?.trim()))
}

fn causes(lines: &[&str]) -> Vec<String> {
    let mut causes: Vec<String> = Vec::new();
    let mut wanted = false;
    let mut inside = false;
    let mut list = false;
    for (index, line) in lines.iter().enumerate() {
        let text = line.trim();
        if let Some(cause) = strip_caused_by(line) {
            inside = cause.is_empty();
            wanted = inside;
            list = inside;
            if !inside {
                causes.push(cause.to_owned());
            }
            continue;
        }
        if !line.starts_with(char::is_whitespace) {
            if !causes.is_empty() || (index > 0 && is_error(line)) {
                break;
            }
            inside = false;
            continue;
        }
        if !inside {
            continue;
        }
        if is_snippet(text) {
            wanted = true;
            continue;
        }
        let numbered = numbered(text).filter(|_| list);
        list = numbered.is_some();
        if wanted || list {
            causes.push(numbered.unwrap_or(text).to_owned());
            wanted = false;
        }
    }
    causes.dedup();
    causes
}

fn strip_caused_by(line: &str) -> Option<&str> {
    let start = "Caused by:";
    starts_with(line, start)
        .then(|| line.trim_start().get(start.len()..))
        .flatten()
        .map(str::trim)
}

fn is_snippet(text: &str) -> bool {
    text.trim_start_matches(|c: char| c.is_ascii_digit())
        .trim_start()
        .starts_with('|')
}

fn numbered(text: &str) -> Option<&str> {
    let (number, cause) = text.split_once(": ")?;
    (!number.is_empty() && number.bytes().all(|byte| byte.is_ascii_digit())).then_some(cause)
}

fn starts_with(line: &str, prefix: &str) -> bool {
    line.trim_start()
        .get(..prefix.len())
        .is_some_and(|start| start.eq_ignore_ascii_case(prefix))
}

fn is_error(line: &str) -> bool {
    ["error:", "error[", "fatal:"]
        .iter()
        .any(|start| starts_with(line, start))
}

fn is_noise(line: &str) -> bool {
    ["warning:", "go: downloading ", "go: finding ", "Picked up "]
        .iter()
        .any(|prefix| starts_with(line, prefix))
        || (line.starts_with(char::is_whitespace) && starts_with(line, "at "))
}

fn location(line: &str) -> Option<String> {
    let text = line.trim();
    if let Some(place) = text.strip_prefix("--> ") {
        return Some(format!("at {place}"));
    }
    (text.starts_with("on ") && text.contains(" line "))
        .then(|| text.trim_end_matches(':').to_owned())
}

#[cfg(test)]
mod tests {
    use super::summary;

    #[test]
    fn a_rustfmt_error_keeps_its_place_and_drops_the_shuffled_warning() {
        let text = |set: &str| {
            format!(
                "Warning: can't set `ignore = IgnoreList {{ path_set: {{{set}}} }}`, unstable features are only available in nightly channel.\nerror: this file contains an unclosed delimiter\n --> src/lib.rs:1:13\n  |\n1 | fn main( {{}}\n"
            )
        };
        let told = "error: this file contains an unclosed delimiter at src/lib.rs:1:13";
        assert_eq!(summary(&text("\"a\", \"b\"")), told);
        assert_eq!(summary(&text("\"b\", \"a\"")), told);
    }

    #[test]
    fn a_line_that_only_introduces_the_reason_takes_the_next_one() {
        assert_eq!(
            summary(
                "go: downloading example.com/b v1.0.0\ngo: finding module for package example.com/c\ngo: example.com/a imports\n\texample.com/c: cannot find module\n"
            ),
            "go: example.com/a imports example.com/c: cannot find module"
        );
        assert_eq!(
            summary(
                "Could not format because the source could not be parsed:\n\nline 2, column 1 of d.dart: Expected an identifier.\n  |\n"
            ),
            "Could not format because the source could not be parsed: line 2, column 1 of d.dart: Expected an identifier."
        );
    }

    #[test]
    fn cargo_progress_before_the_error_is_dropped() {
        assert_eq!(
            summary(
                "    Blocking waiting for file lock on package cache\n    Updating crates.io index\nerror: failed to parse manifest at `Cargo.toml`\n"
            ),
            "error: failed to parse manifest at `Cargo.toml`"
        );
    }

    #[test]
    fn the_cause_of_an_error_is_kept() {
        for (text, told) in [
            (
                "error: failed to download `cfg-if v1.0.0`\n\nCaused by:\n  attempting to make an HTTP request, but --offline was specified\n",
                "error: failed to download `cfg-if v1.0.0`: attempting to make an HTTP request, but --offline was specified",
            ),
            (
                "    Updating crates.io index\nerror: failed to get `a` as a dependency of package `b v0.1.0 (/b)`\n\nCaused by:\n  failed to load source for dependency `a`\n\nCaused by:\n  unable to update /a\n\nCaused by:\n  No such file or directory (os error 2)\n",
                "error: failed to get `a` as a dependency of package `b v0.1.0 (/b)`: failed to load source for dependency `a`: unable to update /a: No such file or directory (os error 2)",
            ),
            (
                "error: failed to parse manifest at `/b/Cargo.toml`\r\n\r\nCaused by:\r\n  TOML parse error at line 1, column 9\r\n    |\r\n  1 | [package\r\n    |         ^\r\n  unclosed table, expected `]`\r\n",
                "error: failed to parse manifest at `/b/Cargo.toml`: TOML parse error at line 1, column 9: unclosed table, expected `]`",
            ),
            (
                "Error: Cannot load config\n\nCaused by:\n    0: cannot read a.toml\n    1: Permission denied (os error 13)\n",
                "Error: Cannot load config: cannot read a.toml: Permission denied (os error 13)",
            ),
            (
                "java.lang.RuntimeException: no\n\tat a.B.c(B.java:1)\nCaused by: java.io.IOException: disk full\n\tat a.D.e(D.java:2)\n\t... 23 more\n",
                "java.lang.RuntimeException: no: java.io.IOException: disk full",
            ),
            (
                "error: a\n\nCaused by:\n  one\nerror: b\n\nCaused by:\n  two\n",
                "error: a: one",
            ),
            ("error: a\nerror: b\n\nCaused by:\n  two\n", "error: a"),
            (
                "error: build failed\n\nCaused by:\n  process exited with 101\n  --- stderr\n  stack backtrace:\n     0: std::panicking::begin\n     1: core::ops::call_once\n",
                "error: build failed: process exited with 101",
            ),
            ("error: a\nCaused by:\n", "error: a"),
            ("Caused by:\n  b\n", "Caused by: b"),
        ] {
            assert_eq!(summary(text), told, "{text}");
        }
    }

    #[test]
    fn a_long_message_still_ends_with_the_first_cause_of_all() {
        let told = summary(&format!(
            "error: {}\n\nCaused by:\n  {}\n\nCaused by:\n  no space left on device\n",
            "a".repeat(300),
            "b".repeat(300)
        ));
        assert!(told.ends_with(": no space left on device"), "{told}");
        assert!(told.starts_with("error: aaa"), "{told}");
        let told = summary(&format!(
            "error: {}\n\nCaused by:\n  {}\n",
            "a".repeat(900),
            "\u{e9}".repeat(900)
        ));
        assert!(told.chars().count() <= 410, "{told}");
    }

    #[test]
    fn every_cause_of_a_long_message_is_kept() {
        let causes: Vec<String> = (0..4)
            .map(|n| format!("cause {n} {}", "x".repeat(200)))
            .collect();
        let text = format!(
            "error: {}\n\nCaused by:\n  {}\n",
            "a".repeat(300),
            causes.join("\n\nCaused by:\n  ")
        );
        let told = summary(&text);
        for n in 0..4 {
            assert!(told.contains(&format!(": cause {n} ")), "{told}");
        }
        assert!(told.chars().count() <= 425, "{told}");
    }

    #[test]
    fn a_cut_never_splits_a_grapheme_cluster() {
        use unicode_segmentation::UnicodeSegmentation as _;

        for cluster in [
            "e\u{301}",
            "\u{1f1fa}\u{1f1f3}",
            "\u{1f468}\u{200d}\u{1f469}\u{200d}\u{1f467}",
        ] {
            for before in 0..8 {
                let text = format!("{}{}", "a".repeat(before), cluster.repeat(300));
                let told = summary(&text);
                let shown = told.strip_suffix("...").unwrap();
                assert!(text.starts_with(shown), "{told}");
                assert_eq!(
                    text.graphemes(true)
                        .take(shown.graphemes(true).count())
                        .collect::<String>(),
                    shown
                );
                assert!(shown.chars().count() <= 400, "{told}");
            }
        }
    }

    #[test]
    fn a_traceback_joins_the_error_and_its_causes_instead_of_replacing_them() {
        let trace = "Traceback (most recent call last):\n  File \"a.py\", line 1, in f\n    x\nKeyError: 'x'\n";
        assert_eq!(
            summary(&format!(
                "{trace}error: could not compile `demo`\n\nCaused by:\n  disk full\n"
            )),
            "error: could not compile `demo`: disk full: KeyError: 'x'"
        );
        let indented = format!("  {}\n", trace.trim_end().replace('\n', "\n  "));
        assert_eq!(
            summary(&format!(
                "error: failed to run custom build command for `pyb v0.1.0`\n\nCaused by:\n  process didn't exit successfully (exit status: 1)\n  --- stderr\n{indented}"
            )),
            "error: failed to run custom build command for `pyb v0.1.0`: process didn't exit successfully (exit status: 1): KeyError: 'x'"
        );
    }

    #[test]
    fn a_long_list_of_causes_says_how_many_are_left_out() {
        let causes: Vec<String> = (0..3000).map(|n| format!("cause {n}")).collect();
        let causes = format!("\nCaused by:\n  {}\n", causes.join("\n\nCaused by:\n  "));
        let told = summary(&format!("error: a\n{causes}"));
        assert!(
            told.contains("cause 0: ") && told.ends_with("cause 2999"),
            "{told}"
        );
        assert!(told.contains("(2984 more causes, see --verbose)"), "{told}");
        assert!(told.len() < 1000, "{}", told.len());
    }

    #[test]
    fn a_traceback_cut_off_before_its_error_still_says_something() {
        assert_eq!(
            summary("Traceback (most recent call last):\n  File \"a.py\", line 1, in f\n    x\n"),
            "Traceback (most recent call last):"
        );
    }

    #[test]
    fn a_fatal_line_stays_beside_a_traceback_and_a_yaml_error_keeps_its_place() {
        let trace = "Traceback (most recent call last):\n  File \"a.py\", line 1, in f\n    g()\n";
        assert_eq!(
            summary(&format!(
                "fatal: database is locked\n{trace}SystemExit: 1\n"
            )),
            "fatal: database is locked: SystemExit: 1"
        );
        assert_eq!(
            summary(&format!(
                "{trace}ScannerError: while scanning a simple key\n  in \"x.yml\", line 3, column 1\ncould not find expected ':'\n  in \"x.yml\", line 4, column 1\n"
            )),
            "ScannerError: while scanning a simple key in \"x.yml\", line 3, column 1 could not find expected ':' in \"x.yml\", line 4, column 1"
        );
    }

    #[test]
    fn a_python_traceback_shows_the_raised_error() {
        assert_eq!(
            summary(
                "Traceback (most recent call last):\n  File \"/x/main.py\", line 3, in <module>\n    run()\n  File \"/x/lib.py\", line 9, in run\n    raise ValueError(\"no config\")\nValueError: no config\n"
            ),
            "ValueError: no config"
        );
        assert_eq!(
            summary("  File \"bad.py\", line 1\n    def(\n       ^\nSyntaxError: invalid syntax\n"),
            "SyntaxError: invalid syntax at bad.py:1"
        );
        assert_eq!(
            summary(
                "Traceback (most recent call last):\n  File \"a.py\", line 1, in f\n    open(x)\nFileNotFoundError: [Errno 2] No such file: 'x'\n\nThe above exception was the direct cause of the following exception:\n\nTraceback (most recent call last):\n  File \"b.py\", line 2, in g\n    f()\nRuntimeError: cannot load\n"
            ),
            "RuntimeError: cannot load: FileNotFoundError: [Errno 2] No such file: 'x'"
        );
        assert_eq!(
            summary(
                "error: hook failed\nTraceback (most recent call last):\n  File \"a.py\", line 1, in f\n    g()\nKeyError:\n  'name'\n"
            ),
            "error: hook failed: KeyError: 'name'"
        );
        assert_eq!(
            summary(
                "  + Exception Group Traceback (most recent call last):\n  |   File \"a.py\", line 1, in f\n  |     g()\n  | ExceptionGroup: two failed (2 sub-exceptions)\n"
            ),
            "ExceptionGroup: two failed (2 sub-exceptions)"
        );
    }

    #[test]
    fn a_terraform_error_keeps_its_line() {
        assert_eq!(
            summary(
                "Error: Unclosed configuration block\n\n  on m.tf line 1, in resource \"a\":\n   1: resource \"a\" {\n"
            ),
            "Error: Unclosed configuration block on m.tf line 1, in resource \"a\""
        );
    }

    #[test]
    fn stack_frames_are_dropped_and_long_lines_are_cut() {
        assert_eq!(
            summary("java.lang.IllegalStateException: no\n\tat a.B.c(B.java:1)\n"),
            "java.lang.IllegalStateException: no"
        );
        assert_eq!(summary(&"é".repeat(500)).chars().count(), 403);
        assert_eq!(
            summary(
                "hadolint: empty input\nCallStack (from HasCallStack):\n  error, called at Text.hs:1:1\n"
            ),
            "hadolint: empty input"
        );
        assert_eq!(summary("warning: only this\n"), "warning: only this");
        assert_eq!(summary(""), "");
    }
}
