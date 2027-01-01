use std::borrow::Cow;
use std::ffi::OsString;
use std::io::{ErrorKind, Read, Write};
use std::path::{Path, PathBuf};
use std::process::{ExitCode, Stdio};
use std::sync::LazyLock;

use rasp_write::Pipes;
use regex::{Captures, Regex};

const RELAYED: &str = "RASP_SLASH_CHILD";

const LOCATION: &str = r"(?:[A-Za-z]:\\[^\s:\x1b\]]*|[A-Za-z0-9_.~][^\s:\x1b\]]*\\[^\s:\x1b\]]*)";

static RULES: LazyLock<Vec<(Regex, &'static str)>> = LazyLock::new(|| {
    [
        (
            r"^((?:\x1b\[[0-9;]*m|[ \t])*(?:-->|Would reformat:|---|\+\+\+)(?:\x1b\[[0-9;]*m|[ \t])*)((?:[A-Za-z]:)?[^:\x1b\r\n]*)"
                .to_owned(),
            r"\",
        ),
        (
            r"^((?:\x1b\[[0-9;]*m)*)((?:[A-Za-z]:)?[^:\x1b\r\n]*)((?:\x1b\[[0-9;]*m)*:(?:\x1b\[[0-9;]*m)*[0-9]+)"
                .to_owned(),
            r"\",
        ),
        (
            format!(
                r"(?m)^((?:\x1b\[[0-9;]*m)*(?:[ \t]*(?:\x1b\[[0-9;]*m)*(?:-->|╭─\[|,-\[)(?:\x1b\[[0-9;]*m)*[ \t]*|Would reformat: |(?:---|\+\+\+) |error: Failed to [a-z]+ )?(?:\x1b\[[0-9;]*m)*)({LOCATION})"
            ),
            r"\",
        ),
        (
            r#"("(?:filename|path|file|filePath|uri)"[ \t]*:[ \t]*")((?:[^"\\]|\\.)*)"#.to_owned(),
            r"\\",
        ),
        (
            r#"(\b(?:name|classname|file)=")([^"<>\s]*\\[^"<>\s]*)"#.to_owned(),
            r"\",
        ),
        (
            r#"(\b(?:file|sourcepath)=)([^,;\s"]*\\[^,;\s"]*)"#.to_owned(),
            r"\",
        ),
        (format!(r"(?m)(^::[a-z]+ [^\n]*?::)({LOCATION})"), r"\"),
    ]
    .into_iter()
    .filter_map(|(pattern, separator)| Regex::new(&pattern).ok().map(|regex| (regex, separator)))
    .collect()
});

pub(crate) fn path(path: &Path) -> String {
    let text = path.to_string_lossy();
    if cfg!(windows) {
        forward(&text)
    } else {
        text.into_owned()
    }
}

pub(crate) fn path_buf(path: &Path) -> PathBuf {
    if cfg!(windows) {
        PathBuf::from(forward(&path.to_string_lossy()))
    } else {
        path.to_path_buf()
    }
}

pub(crate) fn serialize<S: serde::Serializer>(
    value: &Path,
    serializer: S,
) -> Result<S::Ok, S::Error> {
    serializer.serialize_str(&path(value))
}

pub(crate) fn tool_text(text: &str) -> Cow<'_, str> {
    if cfg!(windows) {
        located(text)
    } else {
        Cow::Borrowed(text)
    }
}

fn forward(text: &str) -> String {
    let plain = text.strip_prefix(r"\\?\").unwrap_or(text);
    plain.replace('\\', "/")
}

static HUNK: LazyLock<Option<Regex>> = LazyLock::new(|| {
    Regex::new(r"^(?:\x1b\[[0-9;]*m)*@@ -[0-9]+(?:,([0-9]+))? \+[0-9]+(?:,([0-9]+))? @@").ok()
});

static EXCERPT: LazyLock<Option<Regex>> = LazyLock::new(|| {
    Regex::new(
        r"^(?:\x1b\[[0-9;]*m|[ \t0-9])*(?:[|\u{2502}]|[-+](?:\x1b\[[0-9;]*m)*(?:[ \t\r\n]|$))",
    )
    .ok()
});

#[derive(Debug, Default)]
struct Hunk {
    old: usize,
    new: usize,
}

impl Hunk {
    fn holds(&mut self, line: &str) -> bool {
        if self.old == 0 && self.new == 0 {
            if let Some(found) = HUNK.as_ref().and_then(|hunk| hunk.captures(line)) {
                let lines = |group| {
                    found
                        .get(group)
                        .map_or(Some(1), |count| count.as_str().parse().ok())
                        .unwrap_or_default()
                };
                (self.old, self.new) = (lines(1), lines(2));
            }
            return false;
        }
        match first_of(line) {
            Some('-') => self.old = self.old.saturating_sub(1),
            Some('+') => self.new = self.new.saturating_sub(1),
            Some('\\') => {}
            _ => {
                self.old = self.old.saturating_sub(1);
                self.new = self.new.saturating_sub(1);
            }
        }
        true
    }
}

fn first_of(line: &str) -> Option<char> {
    let mut rest = line;
    while let Some(code) = rest.strip_prefix("\u{1b}[") {
        rest = code.split_once('m')?.1;
    }
    rest.chars().next()
}

fn located(text: &str) -> Cow<'_, str> {
    located_after(&mut Hunk::default(), text)
}

fn located_after<'a>(hunk: &mut Hunk, text: &'a str) -> Cow<'a, str> {
    if !text.contains('\\') && !text.contains("@@") && hunk.old == 0 && hunk.new == 0 {
        return Cow::Borrowed(text);
    }
    let mut out = String::with_capacity(text.len());
    for line in text.split_inclusive('\n') {
        let is_code = hunk.holds(line)
            || EXCERPT
                .as_ref()
                .is_some_and(|excerpt| excerpt.is_match(line));
        if is_code {
            out.push_str(line);
        } else {
            out.push_str(&relocated(line));
        }
    }
    Cow::Owned(out)
}

fn relocated(text: &str) -> Cow<'_, str> {
    let mut out = Cow::Borrowed(text);
    for (regex, separator) in RULES.iter() {
        let replaced = regex.replace_all(&out, |caps: &Captures<'_>| {
            let lead = caps.get(1).map_or("", |found| found.as_str());
            let path = caps.get(2).map_or("", |found| found.as_str());
            let rest = caps.get(3).map_or("", |found| found.as_str());
            format!("{lead}{}{rest}", path.replace(separator, "/"))
        });
        if let Cow::Owned(changed) = replaced {
            out = Cow::Owned(changed);
        }
    }
    out
}

pub(crate) fn relay(command: &str, args: &[OsString]) -> anyhow::Result<Option<ExitCode>> {
    if !cfg!(windows)
        || std::env::var_os(RELAYED).is_some()
        || args.iter().any(|arg| arg == "--lsp")
        || reads_stdin(args) && !args.iter().any(|arg| arg == "--diff")
    {
        return Ok(None);
    }
    let mut child = crate::child::rasp()?;
    _ = child
        .arg(command)
        .args(args)
        .env(RELAYED, "1")
        .stdin(Stdio::inherit())
        .stderr(Stdio::inherit());
    if crate::style::Style::stdout().color {
        _ = child.env("CLICOLOR_FORCE", "1");
    }
    let mut child = crate::process_tree::ProcessTree::foreground(
        &mut child,
        Pipes {
            stdout: true,
            ..Pipes::NONE
        },
    )?;
    let passed_on = child.take_stdout().map_or(Ok(()), |output| {
        pass_on(output, &mut rasp_write::stdout().lock())
    });
    let status = child.wait()?;
    passed_on?;
    Ok(Some(ExitCode::from(
        status
            .code()
            .and_then(|code| u8::try_from(code).ok())
            .unwrap_or(2),
    )))
}

fn reads_stdin(args: &[OsString]) -> bool {
    args.iter().any(|arg| {
        arg == "-"
            || arg
                .to_str()
                .is_some_and(|arg| arg.starts_with("--stdin-filename"))
    })
}

fn pass_on(mut output: impl Read, out: &mut impl Write) -> std::io::Result<()> {
    let mut chunk = vec![0; 1 << 16];
    let mut unfinished = Vec::new();
    let mut hunk = Hunk::default();
    loop {
        let count = match output.read(&mut chunk) {
            Err(error) if error.kind() == ErrorKind::Interrupted => continue,
            count => count?,
        };
        let read = chunk.get(..count).unwrap_or_default();
        let after_lines = read
            .iter()
            .rposition(|byte| *byte == b'\n')
            .map(|at| at + 1);
        let (lines, rest) = read.split_at(after_lines.unwrap_or_default());
        if after_lines.is_some() || count == 0 {
            unfinished.extend_from_slice(lines);
            out.write_all(
                located_after(&mut hunk, &String::from_utf8_lossy(&unfinished)).as_bytes(),
            )?;
            out.flush()?;
            unfinished.clear();
        }
        if count == 0 {
            return Ok(());
        }
        unfinished.extend_from_slice(rest);
    }
}

#[cfg(test)]
mod tests {
    use std::io::{Read, Write};

    use super::{forward, located, pass_on};

    struct Steps<'a> {
        left: std::slice::Iter<'a, &'a [u8]>,
        written: std::rc::Rc<std::cell::RefCell<Vec<u8>>>,
        before_each: Vec<Vec<u8>>,
    }

    impl Read for &mut Steps<'_> {
        fn read(&mut self, into: &mut [u8]) -> std::io::Result<usize> {
            self.before_each.push(self.written.borrow().clone());
            let step = self.left.next().copied().unwrap_or_default();
            into[..step.len()].copy_from_slice(step);
            Ok(step.len())
        }
    }

    struct Shared(std::rc::Rc<std::cell::RefCell<Vec<u8>>>);

    impl Write for Shared {
        fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
            self.0.borrow_mut().write(bytes)
        }

        fn flush(&mut self) -> std::io::Result<()> {
            Ok(())
        }
    }

    #[test]
    fn a_line_is_passed_on_before_the_next_one_is_there() {
        let steps: [&[u8]; 6] = [
            b"File change detected...\n --> src\\",
            b"\xc3",
            b"\xa9.py:1:1\n",
            b"\n\n",
            b"src\\end.py:2:1",
            b": F401",
        ];
        let written = std::rc::Rc::default();
        let mut steps = Steps {
            left: steps.iter(),
            written: std::rc::Rc::clone(&written),
            before_each: Vec::new(),
        };
        pass_on(&mut steps, &mut Shared(std::rc::Rc::clone(&written))).unwrap();
        let first = "File change detected...\n";
        let second = format!("{first} --> src/\u{e9}.py:1:1\n");
        let third = format!("{second}\n\n");
        assert_eq!(
            steps.before_each,
            ["", first, first, &second, &third, &third, &third]
                .map(|text| text.as_bytes().to_vec())
        );
        assert_eq!(
            String::from_utf8(written.borrow().clone()).unwrap(),
            format!("{third}src/end.py:2:1: F401")
        );
    }

    #[test]
    fn a_line_that_is_longer_than_one_read_stays_whole() {
        let text = format!("src\\a.py:1:1: {}\nsrc\\b.py:1:1", "x".repeat(300_000));
        let mut out = Vec::new();
        pass_on(text.as_bytes(), &mut out).unwrap();
        assert_eq!(String::from_utf8(out).unwrap(), located(&text));
        let mut none = Vec::new();
        pass_on(&b""[..], &mut none).unwrap();
        assert_eq!(none, b"");
    }

    #[test]
    fn rewrites_the_location_lines_of_ruff_output() {
        let text = concat!(
            "unformatted: File would be reformatted\n",
            " --> src\\cart.py:1:11\n",
            "  |\n",
            "1 + def total(items):\n",
            "src\\app.py:1:8: F401 [*] `os` imported but unused\n",
            "Would reformat: src\\cart.py\n",
            "error: Failed to parse src\\bad.py:1:1: Expected an expression\n",
            "C:\\work\\shop\\a.py:2:1: E999\n",
        );
        assert_eq!(
            located(text),
            concat!(
                "unformatted: File would be reformatted\n",
                " --> src/cart.py:1:11\n",
                "  |\n",
                "1 + def total(items):\n",
                "src/app.py:1:8: F401 [*] `os` imported but unused\n",
                "Would reformat: src/cart.py\n",
                "error: Failed to parse src/bad.py:1:1: Expected an expression\n",
                "C:/work/shop/a.py:2:1: E999\n",
            )
        );
    }

    #[test]
    fn rewrites_diff_headers_but_never_the_code_in_a_diff() {
        let text = "--- src\\cart.py\n+++ src\\cart.py\n@@ -1 +1 @@\n-print( \"a\\nb\" )\n+print(\"a\\nb\")\n";
        assert_eq!(
            located(text),
            "--- src/cart.py\n+++ src/cart.py\n@@ -1 +1 @@\n-print( \"a\\nb\" )\n+print(\"a\\nb\")\n"
        );
    }

    const PATCH: &str = concat!(
        "--- src\\cart.py\n",
        "+++ src\\cart.py\n",
        "@@ -1,4 +1,3 @@\n",
        "-import os\n",
        " PATHS = {\n",
        "     \"filename\": \"src\\\\app.py\",\n",
        "+a\\b = 1\n",
        "--- c\\d\n",
        "\\ No newline at end of file\n",
        "--- src\\next.py\n",
        "+++ src\\next.py\n",
        "\u{1b}[36m@@ -1 +1 @@\u{1b}[0m\n",
        "\u{1b}[31m-{\"path\": \"a\\\\b\"}\u{1b}[0m\n",
        "\u{1b}[32m+{\"path\": \"c\\\\d\"}\u{1b}[0m\n",
        "src\\end.py:1:1: F401\n",
    );

    fn patch_with_forward_headers() -> String {
        PATCH
            .replace("src\\cart.py", "src/cart.py")
            .replace("src\\next.py", "src/next.py")
            .replace("src\\end.py", "src/end.py")
    }

    #[test]
    fn a_patch_keeps_the_strings_of_the_code() {
        assert_eq!(located(PATCH), patch_with_forward_headers());
    }

    #[test]
    fn a_patch_that_comes_in_pieces_keeps_the_strings_of_the_code() {
        for size in [1, 7, 40] {
            let steps: Vec<&[u8]> = PATCH.as_bytes().chunks(size).collect();
            let mut steps = Steps {
                left: steps.iter(),
                written: std::rc::Rc::default(),
                before_each: Vec::new(),
            };
            let mut out = Vec::new();
            pass_on(&mut steps, &mut out).unwrap();
            assert_eq!(
                String::from_utf8(out).unwrap(),
                patch_with_forward_headers()
            );
        }
    }

    #[test]
    fn an_excerpt_keeps_the_strings_of_the_code() {
        let text = concat!(
            "  |\n",
            "3 |     \"filename\": \"src\\\\app.py\",\n",
            "\u{1b}[1m 4 |\u{1b}[0m     file=a\\b\n",
            " 5 \u{2502}     \"path\": \"src\\\\app.py\",\n",
            "  - \"path\": \"src\\\\app.py\"\n",
            "6 + \"path\": \"src\\\\app.py\"\n",
        );
        assert_eq!(located(text), text);
    }

    #[test]
    fn code_from_standard_input_is_not_passed_on() {
        let reads =
            |args: &[&str]| super::reads_stdin(&args.iter().map(Into::into).collect::<Vec<_>>());
        assert!(reads(&["--fix", "-"]));
        assert!(reads(&["--stdin-filename", "a.py"]));
        assert!(reads(&["--stdin-filename=a.py"]));
        assert!(!reads(&["--fix", "src"]));
    }

    #[test]
    fn keeps_colour_codes_around_the_arrow() {
        let text = " \u{1b}[1;94m-->\u{1b}[0m src\\cart.py:1:11\n";
        assert_eq!(
            located(text),
            " \u{1b}[1;94m-->\u{1b}[0m src/cart.py:1:11\n"
        );
    }

    #[test]
    fn rewrites_the_whole_of_a_path_with_spaces() {
        let text = concat!(
            " --> C:\\my work\\a b\\c d.py:1:11\n",
            "Would reformat: my work\\a b.py\n",
            "--- my work\\a b.py\n",
            "+++ my work\\a b.py\n",
            "my work\\a b\\c.py:3:1: W605 Invalid escape sequence: `\\d`\n",
        );
        assert_eq!(
            located(text),
            concat!(
                " --> C:/my work/a b/c d.py:1:11\n",
                "Would reformat: my work/a b.py\n",
                "--- my work/a b.py\n",
                "+++ my work/a b.py\n",
                "my work/a b/c.py:3:1: W605 Invalid escape sequence: `\\d`\n",
            )
        );
    }

    #[test]
    fn leaves_text_without_paths_alone() {
        let text = "1 file would be reformatted\nFound 1 error.\n";
        assert_eq!(located(text), text);
    }

    #[test]
    fn rewrites_paths_in_every_lint_output_format() {
        let cases = [
            (
                "{\"filename\": \"C:\\\\work\\\\src\\\\app.py\", \"message\": \"a\\\\b\"}",
                "{\"filename\": \"C:/work/src/app.py\", \"message\": \"a\\\\b\"}",
            ),
            (
                "{\"location\":{\"path\":\"src\\\\app.py\"}}",
                "{\"location\":{\"path\":\"src/app.py\"}}",
            ),
            (
                "<testsuite name=\"src\\app.py\" tests=\"1\">\n<testcase name=\"org.ruff.F401\" classname=\"src\\app.py\">",
                "<testsuite name=\"src/app.py\" tests=\"1\">\n<testcase name=\"org.ruff.F401\" classname=\"src/app.py\">",
            ),
            (
                "<file name=\"src\\index.ts\">",
                "<file name=\"src/index.ts\">",
            ),
            (
                "::error title=Ruff (F401),file=C:\\work\\src\\app.py,line=1,col=8::src\\app.py:1:8: F401 `os` imported but unused",
                "::error title=Ruff (F401),file=C:/work/src/app.py,line=1,col=8::src/app.py:1:8: F401 `os` imported but unused",
            ),
            (
                "##vso[task.logissue type=error;sourcepath=src\\app.py;linenumber=1;]F401",
                "##vso[task.logissue type=error;sourcepath=src/app.py;linenumber=1;]F401",
            ),
            (
                "  ! eslint(no-debugger): `debugger` statement is not allowed\n   ,-[src\\index.ts:2:1]\n 2 | debugger;\n   ╭─[src\\index.ts:2:1]",
                "  ! eslint(no-debugger): `debugger` statement is not allowed\n   ,-[src/index.ts:2:1]\n 2 | debugger;\n   ╭─[src/index.ts:2:1]",
            ),
            (
                "src\\app.py:\n  1:8 F401 `os` imported but unused\n",
                "src/app.py:\n  1:8 F401 `os` imported but unused\n",
            ),
        ];
        for (text, expected) in cases {
            assert_eq!(located(text), expected);
        }
    }

    #[test]
    fn leaves_code_and_messages_with_backslashes_alone() {
        let text = "W605 Invalid escape sequence: `\\d`\n  |\n1 | re.compile(\"a\\d\")\n  |\n";
        assert_eq!(located(text), text);
    }

    #[test]
    fn forward_drops_the_verbatim_prefix() {
        assert_eq!(forward(r"\\?\C:\work\shop"), "C:/work/shop");
        assert_eq!(forward(r"src\cart.py"), "src/cart.py");
    }
}
