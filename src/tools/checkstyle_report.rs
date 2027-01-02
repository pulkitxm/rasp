use std::borrow::Cow;
use std::path::Path;
use std::sync::LazyLock;

use regex::{Captures, Regex};

use crate::text::Text;

#[derive(Debug, Default, PartialEq, Eq)]
pub(crate) struct Report {
    pub(crate) violations: Vec<Violation>,
    pub(crate) files: Vec<String>,
    pub(crate) finished: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Reported {
    Error,
    Warning,
    Info,
}

#[derive(Debug, PartialEq, Eq)]
pub(crate) struct Violation {
    pub(crate) file: Text,
    pub(crate) line: usize,
    pub(crate) column: usize,
    pub(crate) level: Reported,
    pub(crate) message: Text,
    pub(crate) rule: Text,
    pub(crate) unfinished: bool,
}

pub(crate) fn read(xml: &str) -> Report {
    let count = xml.matches(ERROR).count();
    let mut report = Report {
        violations: Vec::with_capacity(count),
        ..Report::default()
    };
    let mut file = Text::from("");
    for line in xml.lines() {
        if let Some(name) = line.strip_prefix("<file name=\"") {
            let path = existing(name.strip_suffix("\">").unwrap_or(name));
            file = path.as_str().into();
            report.files.push(path);
        } else if line.starts_with(ERROR) {
            report.violations.push(violation(&file, line));
        } else if line == "</checkstyle>" {
            report.finished = true;
        }
    }
    report
}

fn violation(file: &Text, element: &str) -> Violation {
    let mut found = Violation {
        file: Text::clone(file),
        line: 1,
        column: 1,
        level: Reported::Warning,
        message: Text::from(""),
        rule: Text::from(""),
        unfinished: false,
    };
    let mut text = String::new();
    for (_, [name, value]) in ATTRIBUTE.captures_iter(element).map(|part| part.extract()) {
        match name {
            "line" => found.line = value.parse().unwrap_or(1),
            "column" => found.column = value.parse().unwrap_or(1),
            "severity" => {
                found.level = match value {
                    "error" => Reported::Error,
                    "info" => Reported::Info,
                    _ => Reported::Warning,
                };
            }
            "message" => text = plain(value),
            "source" => {
                let source = plain(value);
                found.rule = rule(&source).into();
                found.unfinished = UNFINISHED.contains(&source.as_str());
            }
            _ => {}
        }
    }
    found.message = if found.unfinished {
        let first = text.lines().next().unwrap_or_default();
        cause(&text).unwrap_or(first).into()
    } else {
        one_line(&text).into()
    };
    found
}

const ERROR: &str = "<error ";

const UNFINISHED: [&str; 2] = [
    "com.puppycrawl.tools.checkstyle.Checker",
    "com.puppycrawl.tools.checkstyle.TreeWalker",
];

pub(crate) fn cause(trace: &str) -> Option<&str> {
    trace
        .lines()
        .rev()
        .filter(|line| line.starts_with("Caused by: "))
        .find_map(|line| line.split_once("Exception: "))
        .map(|(_, reason)| reason.trim())
}

fn rule(source: &str) -> String {
    if let Some((_, id)) = source.split_once('#') {
        return id.to_owned();
    }
    let class = source.rsplit('.').next().unwrap_or(source);
    class.strip_suffix("Check").unwrap_or(class).to_owned()
}

fn one_line(message: &str) -> String {
    if !message.contains('\n') {
        return message.to_owned();
    }
    message
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty())
        .collect::<Vec<_>>()
        .join(" ")
}

fn existing(name: &str) -> String {
    let path = plain(name);
    if rasp_write::exists(Path::new(&path)) {
        return path;
    }
    let literal = unescaped(name);
    if rasp_write::exists(Path::new(&literal)) {
        literal
    } else {
        path
    }
}

fn unescaped(text: &str) -> String {
    quick_xml::escape::unescape(text).map_or_else(|_| text.to_owned(), Cow::into_owned)
}

fn plain(value: &str) -> String {
    let text = CONTROL.replace_all(value, |found: &Captures<'_>| {
        let whole = found.get(0).map_or("", |part| part.as_str());
        if whole.starts_with('&') {
            return whole.to_owned();
        }
        found
            .get(1)
            .and_then(|code| u32::from_str_radix(code.as_str(), 16).ok())
            .and_then(char::from_u32)
            .map_or_else(String::new, String::from)
    });
    unescaped(&text)
}

#[expect(
    clippy::expect_used,
    reason = "the patterns are constants exercised by the tests"
)]
fn pattern(text: &str) -> Regex {
    Regex::new(text).expect("valid checkstyle pattern")
}

static ATTRIBUTE: LazyLock<Regex> = LazyLock::new(|| pattern(r#"(\w+)="([^"]*)""#));

static CONTROL: LazyLock<Regex> =
    LazyLock::new(|| pattern("(?:&(?:amp;)+)?#x([01]?[0-9a-f]|7f|[89][0-9a-f]);"));

#[cfg(test)]
mod tests {
    use super::{Report, Reported, Violation, read};

    fn message(text: &str) -> String {
        let xml = format!(
            "<file name=\"A.java\">\n<error line=\"3\" severity=\"error\" message=\"{text}\" source=\"a.BCheck\"/>\n</file>\n"
        );
        let report = read(&xml);
        assert!(!report.finished);
        report.violations.into_iter().next().unwrap().message.into()
    }

    #[test]
    fn every_part_of_a_finding_is_read() {
        let xml = "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\r\n<checkstyle version=\"14.5.0\">\r\n<file name=\"/a &amp; b/id \u{e9}/A.java\">\r\n<error line=\"1\" severity=\"error\" message=\"Do &lt;b&gt;\" source=\"com.puppycrawl.tools.checkstyle.checks.regexp.RegexpSinglelineCheck#no-to.do #1\"/>\r\n<error line=\"2\" column=\"17\" severity=\"info\" message=\"\" source=\"com.puppycrawl.tools.checkstyle.checks.coding.EmptyStatementCheck\"/>\r\n</file>\r\n</checkstyle>\r\n";
        let file = "/a & b/id \u{e9}/A.java".to_owned();
        let want = Report {
            violations: vec![
                Violation {
                    file: file.as_str().into(),
                    line: 1,
                    column: 1,
                    level: Reported::Error,
                    message: "Do <b>".into(),
                    rule: "no-to.do #1".into(),
                    unfinished: false,
                },
                Violation {
                    file: file.into(),
                    line: 2,
                    column: 17,
                    level: Reported::Info,
                    message: "".into(),
                    rule: "EmptyStatement".into(),
                    unfinished: false,
                },
            ],
            files: vec!["/a & b/id \u{e9}/A.java".to_owned()],
            finished: true,
        };
        assert_eq!(read(xml), want);
    }

    #[test]
    fn a_message_keeps_its_quotes_and_tabs_on_one_line() {
        for (xml, want) in [
            ("a &quot;b&quot; &apos;c&apos;", "a \"b\" 'c'"),
            (
                "Do not.&#10;&#10;  Open an issue.&#10;",
                "Do not. Open an issue.",
            ),
            ("The String &quot;&amp;#x9;&quot;", "The String \"&#x9;\""),
            ("x#x9;y #x7f;#x85;z", "x\ty \u{7f}\u{85}z"),
            ("&amp;amp;#x9;", "&amp;#x9;"),
            (" a ", " a "),
            ("line=1 severity=info", "line=1 severity=info"),
            ("#x41; #xzz; &unknown;", "#x41; #xzz; &unknown;"),
        ] {
            assert_eq!(message(xml), want, "{xml}");
        }
    }

    #[test]
    fn a_finding_about_a_file_that_was_not_finished_says_why_in_one_line() {
        let trace = "Got an exception - a.CheckstyleException: IllegalStateException occurred while parsing file A.java.&#10;#x9;at a.B.c(B.java:1)&#10;Caused by: java.lang.IllegalStateException: 2:0: mismatched input&#10;#x9;at a.B.c(B.java:1)&#10;Caused by: org.antlr.v4.runtime.InputMismatchException&#10;";
        let thrown = "Got an exception - java.lang.IllegalStateException: odd&#10;#x9;at a.B.c(B.java:1)&#10;";
        for (source, text, unfinished, want) in [
            ("Checker", trace, true, "2:0: mismatched input"),
            (
                "Checker",
                thrown,
                true,
                "Got an exception - java.lang.IllegalStateException: odd",
            ),
            (
                "TreeWalker",
                "Java modules are skipped",
                true,
                "Java modules are skipped",
            ),
            ("checks.regexp.RegexpCheck", "a&#10;b", false, "a b"),
        ] {
            let report = read(&format!(
                "<error line=\"1\" message=\"{text}\" source=\"com.puppycrawl.tools.checkstyle.{source}\"/>"
            ));
            let found = report.violations.into_iter().next().unwrap();
            assert_eq!(found.unfinished, unfinished, "{source}");
            assert_eq!(found.message, want);
        }
    }

    #[test]
    fn a_report_without_its_end_is_not_finished() {
        assert_eq!(read(""), Report::default());
        assert!(!read("<checkstyle version=\"14.5.0\">\n<file name=\"A.java\">\n").finished);
        assert!(read("<checkstyle version=\"14.5.0\">\n</checkstyle>\n").finished);
    }
}
