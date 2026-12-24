use std::borrow::Cow;
use std::sync::LazyLock;

use regex::{Captures, Regex};

#[derive(Debug, Default, PartialEq, Eq)]
pub(crate) struct Report {
    pub(crate) violations: Vec<Violation>,
    pub(crate) finished: bool,
}

#[derive(Debug, PartialEq, Eq)]
pub(crate) struct Violation {
    pub(crate) file: String,
    pub(crate) line: usize,
    pub(crate) column: usize,
    pub(crate) error: bool,
    pub(crate) message: String,
    pub(crate) rule: String,
}

pub(crate) fn read(xml: &str) -> Report {
    let mut report = Report::default();
    let mut file = String::new();
    for line in xml.lines() {
        if let Some(name) = line.strip_prefix("<file name=\"") {
            file = plain(name.strip_suffix("\">").unwrap_or(name));
        } else if line.starts_with("<error ") {
            report.violations.push(violation(&file, line));
        } else if line == "</checkstyle>" {
            report.finished = true;
        }
    }
    report
}

fn violation(file: &str, element: &str) -> Violation {
    let mut found = Violation {
        file: file.to_owned(),
        line: 1,
        column: 1,
        error: false,
        message: String::new(),
        rule: String::new(),
    };
    for (_, [name, value]) in ATTRIBUTE.captures_iter(element).map(|part| part.extract()) {
        match name {
            "line" => found.line = value.parse().unwrap_or(1),
            "column" => found.column = value.parse().unwrap_or(1),
            "severity" => found.error = value == "error",
            "message" => found.message = one_line(&plain(value)),
            "source" => found.rule = rule(&plain(value)),
            _ => {}
        }
    }
    found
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
    quick_xml::escape::unescape(&text).map_or_else(|_| text.to_string(), Cow::into_owned)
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
    use super::{Report, Violation, read};

    fn message(text: &str) -> String {
        let xml = format!(
            "<file name=\"A.java\">\n<error line=\"3\" severity=\"error\" message=\"{text}\" source=\"a.BCheck\"/>\n</file>\n"
        );
        let report = read(&xml);
        assert!(!report.finished);
        report.violations.into_iter().next().unwrap().message
    }

    #[test]
    fn every_part_of_a_finding_is_read() {
        let xml = "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\r\n<checkstyle version=\"14.5.0\">\r\n<file name=\"/a &amp; b/id \u{e9}/A.java\">\r\n<error line=\"1\" severity=\"error\" message=\"Do &lt;b&gt;\" source=\"com.puppycrawl.tools.checkstyle.checks.regexp.RegexpSinglelineCheck#no-to.do #1\"/>\r\n<error line=\"2\" column=\"17\" severity=\"info\" message=\"\" source=\"com.puppycrawl.tools.checkstyle.checks.coding.EmptyStatementCheck\"/>\r\n</file>\r\n</checkstyle>\r\n";
        let file = "/a & b/id \u{e9}/A.java".to_owned();
        let want = Report {
            violations: vec![
                Violation {
                    file: file.clone(),
                    line: 1,
                    column: 1,
                    error: true,
                    message: "Do <b>".to_owned(),
                    rule: "no-to.do #1".to_owned(),
                },
                Violation {
                    file,
                    line: 2,
                    column: 17,
                    error: false,
                    message: String::new(),
                    rule: "EmptyStatement".to_owned(),
                },
            ],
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
    fn a_report_without_its_end_is_not_finished() {
        assert_eq!(read(""), Report::default());
        assert!(!read("<checkstyle version=\"14.5.0\">\n<file name=\"A.java\">\n").finished);
        assert!(read("<checkstyle version=\"14.5.0\">\n</checkstyle>\n").finished);
    }
}
