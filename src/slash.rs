use std::borrow::Cow;
use std::ffi::OsString;
use std::io::{ErrorKind, Read, Write};
use std::path::{Path, PathBuf};
use std::process::{ExitCode, Stdio};
use std::sync::LazyLock;

use regex::{Captures, Regex};

const RELAYED: &str = "RASP_SLASH_CHILD";

const LOCATION: &str = r"(?:[A-Za-z]:\\[^\s:\x1b\]]*|[A-Za-z0-9_.~][^\s:\x1b\]]*\\[^\s:\x1b\]]*)";

static RULES: LazyLock<Vec<(Regex, &'static str)>> = LazyLock::new(|| {
    [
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

fn located(text: &str) -> Cow<'_, str> {
    let mut out = Cow::Borrowed(text);
    for (regex, separator) in RULES.iter() {
        let replaced = regex.replace_all(&out, |caps: &Captures<'_>| {
            let lead = caps.get(1).map_or("", |found| found.as_str());
            let path = caps.get(2).map_or("", |found| found.as_str());
            format!("{lead}{}", path.replace(separator, "/"))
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
    {
        return Ok(None);
    }
    let mut child = crate::child::rasp()?;
    _ = child
        .arg(command)
        .args(args)
        .env(RELAYED, "1")
        .stdin(Stdio::inherit())
        .stdout(Stdio::piped())
        .stderr(Stdio::inherit());
    if crate::style::Style::stdout().color {
        _ = child.env("CLICOLOR_FORCE", "1");
    }
    let mut child = crate::process_tree::ProcessTree::foreground(&mut child)?;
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

fn pass_on(mut output: impl Read, out: &mut impl Write) -> std::io::Result<()> {
    let mut chunk = vec![0; 1 << 16];
    let mut unfinished = Vec::new();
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
            out.write_all(located(&String::from_utf8_lossy(&unfinished)).as_bytes())?;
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

    #[test]
    fn keeps_colour_codes_around_the_arrow() {
        let text = " \u{1b}[1;94m-->\u{1b}[0m src\\cart.py:1:11\n";
        assert_eq!(
            located(text),
            " \u{1b}[1;94m-->\u{1b}[0m src/cart.py:1:11\n"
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
