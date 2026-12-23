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
    let lines: Vec<&str> = text
        .lines()
        .filter(|line| !line.trim().is_empty())
        .collect();
    let error = lines.iter().position(|line| is_error(line)).unwrap_or(0);
    if let Some((message, causes)) = traceback(&lines) {
        return shortened(&message, &causes);
    }
    let mut told = lines
        .iter()
        .skip(error)
        .filter(|line| !is_noise(line))
        .copied();
    let Some(first) = told.next().or_else(|| lines.first().copied()) else {
        return String::new();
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
    causes.retain(|cause| !message.ends_with(cause.as_str()));
    shortened(&message, &causes)
}

fn shortened(message: &str, causes: &[String]) -> String {
    let parts: Vec<&str> = std::iter::once(message)
        .chain(causes.iter().map(String::as_str))
        .collect();
    let lengths: Vec<usize> = parts.iter().map(|part| part.chars().count()).collect();
    let separators = 2 * causes.len();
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

fn traceback(lines: &[&str]) -> Option<(String, Vec<String>)> {
    let lines: Vec<&str> = lines
        .iter()
        .map(|line| {
            let inner = line.trim_start();
            inner.strip_prefix("| ").unwrap_or(line)
        })
        .collect();
    let first_frame = lines.iter().position(|line| frame(line).is_some())?;
    let mut raised = Vec::new();
    let mut place = None;
    let mut rest = lines.iter().skip(first_frame);
    while let Some(line) = rest.next() {
        if let Some(found) = frame(line) {
            place = Some(found);
            continue;
        }
        if line.starts_with(char::is_whitespace) || starts_with(line, "Traceback ") {
            continue;
        }
        let Some((file, number)) = place.take() else {
            continue;
        };
        let mut told = line.trim().to_owned();
        if told.ends_with(':')
            && let Some(next) = rest.next()
        {
            told.push(' ');
            told.push_str(next.trim());
        }
        if ["SyntaxError", "IndentationError", "TabError"]
            .iter()
            .any(|kind| told.starts_with(kind))
        {
            told = format!("{told} at {file}:{number}");
        }
        raised.push(told);
    }
    raised.reverse();
    raised.dedup();
    let before = lines
        .iter()
        .take(first_frame)
        .find(|line| is_error(line))
        .map(|line| line.trim().to_owned());
    let mut raised = raised.into_iter();
    let message = match before {
        Some(error) => error,
        None => raised.next()?,
    };
    let causes: Vec<String> = raised.collect();
    Some((message, causes))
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
    starts_with(line, "error:") || starts_with(line, "error[")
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
