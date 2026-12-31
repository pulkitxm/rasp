use std::sync::OnceLock;

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::text::Text;

pub(crate) mod rows;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub(crate) enum Severity {
    Off,
    #[serde(alias = "warning")]
    Warn,
    Error,
}

impl JsonSchema for Severity {
    fn schema_name() -> std::borrow::Cow<'static, str> {
        "Severity".into()
    }

    fn json_schema(_: &mut schemars::SchemaGenerator) -> schemars::Schema {
        schemars::json_schema!({
            "type": "string",
            "enum": ["off", "warn", "warning", "error"]
        })
    }
}

impl Severity {
    pub(crate) const fn label(self) -> &'static str {
        match self {
            Self::Off => "off",
            Self::Warn => "warning",
            Self::Error => "error",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub(crate) struct Fix {
    pub(crate) start: usize,
    pub(crate) end: usize,
    pub(crate) replacement: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Finding {
    pub(crate) start: usize,
    pub(crate) end: usize,
    pub(crate) message: String,
    pub(crate) fix: Option<Fix>,
}

impl Finding {
    pub(crate) fn new(start: usize, end: usize, message: impl Into<String>) -> Self {
        Self {
            start,
            end,
            message: message.into(),
            fix: None,
        }
    }

    pub(crate) fn with_fix(mut self, replacement: impl Into<String>) -> Self {
        self.fix = Some(Fix {
            start: self.start,
            end: self.end,
            replacement: replacement.into(),
        });
        self
    }

    pub(crate) fn without_fix(mut self, reason: &str) -> Self {
        self.lose_fix(reason);
        self
    }

    pub(crate) fn lose_fix(&mut self, reason: &str) {
        self.fix = None;
        self.message.push_str(" (");
        self.message.push_str(reason);
        self.message.push(')');
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Diagnostic {
    pub(crate) rule: Text,
    pub(crate) severity: Severity,
    pub(crate) path: Text,
    pub(crate) line: usize,
    pub(crate) column: usize,
    pub(crate) end_line: usize,
    pub(crate) end_column: usize,
    pub(crate) message: Text,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) source: Option<Text>,
    #[serde(default)]
    pub(crate) fixable: bool,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub(crate) unsafe_fix: bool,
}

impl Diagnostic {
    fn engine(&self) -> &str {
        self.rule.split_once('/').map_or("", |(engine, _)| engine)
    }

    fn order_key(&self) -> impl Ord + '_ {
        (
            (&self.path, self.line, self.column),
            (self.engine(), &self.rule, std::cmp::Reverse(self.severity)),
            (&self.message, self.end_line, self.end_column),
            (&self.source, self.fixable),
        )
    }
}

impl Ord for Diagnostic {
    fn cmp(&self, other: &Self) -> std::cmp::Ordering {
        self.order_key().cmp(&other.order_key())
    }
}

impl PartialOrd for Diagnostic {
    fn partial_cmp(&self, other: &Self) -> Option<std::cmp::Ordering> {
        Some(self.cmp(other))
    }
}

#[derive(Debug)]
pub(crate) struct LineIndex {
    starts: Vec<usize>,
    chars: OnceLock<Vec<usize>>,
}

const COUNTED_BLOCK: usize = 1024;

fn char_starts(bytes: &[u8]) -> usize {
    bytes.iter().filter(|byte| **byte & 0xC0 != 0x80).count()
}

impl LineIndex {
    #[expect(clippy::integer_division, reason = "rough capacity estimate")]
    pub(crate) fn new(text: &str) -> Self {
        let mut starts = Vec::with_capacity(text.len() / 32 + 1);
        starts.push(0);
        starts.extend(memchr::memchr_iter(b'\n', text.as_bytes()).map(|at| at + 1));
        Self {
            starts,
            chars: OnceLock::new(),
        }
    }

    fn chars_before(&self, text: &str, offset: usize) -> usize {
        let chars = self.chars.get_or_init(|| {
            let blocks = text.as_bytes().chunks(COUNTED_BLOCK);
            blocks
                .scan(0, |before, block| {
                    let start = *before;
                    *before += char_starts(block);
                    Some(start)
                })
                .collect()
        });
        let block = offset
            .div_euclid(COUNTED_BLOCK)
            .min(chars.len().saturating_sub(1));
        let counted = chars.get(block).copied().unwrap_or(0);
        let rest = text.as_bytes().get(block * COUNTED_BLOCK..offset);
        counted + rest.map_or(0, char_starts)
    }

    pub(crate) fn start_of(&self, line: usize) -> Option<usize> {
        self.starts.get(line.saturating_sub(1)).copied()
    }

    pub(crate) fn line_of(&self, offset: usize) -> usize {
        match self.starts.binary_search(&offset) {
            Ok(index) => index,
            Err(index) => index.saturating_sub(1),
        }
    }

    pub(crate) fn position(&self, text: &str, offset: usize) -> (usize, usize) {
        let line = self.line_of(offset);
        let start = self.starts.get(line).copied().unwrap_or(0);
        let column = text.get(start..offset).map_or(1, |prefix| {
            1 + if prefix.len() < COUNTED_BLOCK {
                char_starts(prefix.as_bytes())
            } else {
                self.chars_before(text, offset) - self.chars_before(text, start)
            }
        });
        (line + 1, column)
    }

    pub(crate) fn rest_of_line<'text>(
        &self,
        text: &'text str,
        line: usize,
        from: usize,
    ) -> &'text str {
        let end = self
            .starts
            .get(line)
            .map_or(text.len(), |next| next.saturating_sub(1));
        text.get(from..end).unwrap_or("").trim_end_matches('\r')
    }

    pub(crate) fn line_text<'text>(&self, text: &'text str, line: usize) -> &'text str {
        let start = self.starts.get(line.saturating_sub(1));
        self.rest_of_line(text, line, start.copied().unwrap_or(0))
    }
}

#[cfg(test)]
mod before;

#[cfg(test)]
mod tests {
    use super::{Diagnostic, LineIndex, Severity};

    fn at_one_place(rule: &str, severity: Severity, message: &str) -> Diagnostic {
        Diagnostic {
            rule: rule.into(),
            severity,
            path: "src/a.ts".into(),
            line: 3,
            column: 7,
            end_line: 3,
            end_column: 9,
            message: message.into(),
            source: None,
            fixable: false,
            unsafe_fix: false,
        }
    }

    #[test]
    fn columns_count_characters_on_lines_of_any_length() {
        let long = "ab\u{e9}\u{65e5}".repeat(2000);
        for text in [
            format!("{long}\n{long}"),
            "ab".repeat(4000),
            format!("a\n{}\u{e9}", "b".repeat(1022)),
        ] {
            let index = LineIndex::new(&text);
            for offset in (0..=text.len() + 1).filter(|at| at % 7 == 0 || *at + 9 > text.len()) {
                let before = text.get(..offset);
                let line = text.as_bytes()[..offset.min(text.len())]
                    .split(|byte| *byte == b'\n')
                    .count()
                    - 1;
                let column = before.map_or(1, |before| {
                    before.rsplit('\n').next().unwrap_or("").chars().count() + 1
                });
                assert_eq!(
                    index.position(&text, offset),
                    (line + 1, column),
                    "{offset}"
                );
            }
        }
    }

    fn permutations(items: &[Diagnostic]) -> Vec<Vec<Diagnostic>> {
        if items.len() <= 1 {
            return vec![items.to_vec()];
        }
        let mut all = Vec::new();
        for index in 0..items.len() {
            let mut rest = items.to_vec();
            let first = rest.remove(index);
            for mut tail in permutations(&rest) {
                tail.insert(0, first.clone());
                all.push(tail);
            }
        }
        all
    }

    #[test]
    fn ties_at_one_position_sort_by_engine_rule_severity_then_message() {
        let expected = vec![
            at_one_place("conflict-markers", Severity::Error, "marker"),
            at_one_place("oxlint/eslint/no-var", Severity::Warn, "var"),
            at_one_place("oxlint/oxlint", Severity::Error, "Failed to open b.ts"),
            at_one_place("oxlint/oxlint", Severity::Warn, "Failed to open a.ts"),
            at_one_place("oxlint/oxlint", Severity::Warn, "Failed to open c.ts"),
            at_one_place("ruff/F401", Severity::Error, "unused"),
            at_one_place("ruff/F811", Severity::Error, "redefined"),
        ];
        for tail in permutations(&expected[2..]) {
            let mut order: Vec<Diagnostic> =
                expected[..2].iter().rev().cloned().chain(tail).collect();
            order.sort();
            assert_eq!(order, expected);
        }
    }

    #[test]
    fn positions_are_one_based() {
        let text = "ab\ncd\n";
        let index = LineIndex::new(text);
        assert_eq!(index.position(text, 0), (1, 1), "start");
        assert_eq!(index.position(text, 4), (2, 2), "second line");
        assert_eq!(index.line_text(text, 2), "cd", "line text");
    }
}
