use super::file::{File, Line};
use super::options::Levels;
use super::report::Report;
use crate::syntax::{Syntax, TokenSyntax};

pub struct CodeLines {
    up_to: Vec<usize>,
}

impl CodeLines {
    pub fn new(file: &File<'_>) -> Self {
        let mut count = 0;
        let up_to = lines_with_code(file, |_| true)
            .into_iter()
            .map(|has_code| {
                count += usize::from(has_code);
                count
            })
            .collect();
        Self { up_to }
    }

    fn between(&self, left_brace: usize, right_brace: usize) -> usize {
        let start = (left_brace + 1).min(right_brace.saturating_sub(1));
        let end = right_brace.saturating_sub(1).max(left_brace + 1);
        let count = |line: usize| self.up_to.get(line).copied().unwrap_or_default();
        count(end) - start.checked_sub(1).map_or(0, count)
    }
}

pub fn lines_with_code(file: &File<'_>, is_code: impl Fn(&TokenSyntax<'_>) -> bool) -> Vec<bool> {
    let mut has_code = vec![false; file.lines.len() + 2];
    let mut line = 1;
    for token in &file.tokens {
        if token.is_present() && is_code(token) {
            line = line_at(&file.lines, line, token.start_position());
            let end = token.end_position_before_trailing_trivia();
            let end = line_at(&file.lines, line, end);
            match has_code.get_mut(line..=end) {
                Some(lines) => lines.fill(true),
                None => file.root.arena().report_broken_tree(),
            }
        }
    }
    has_code
}

fn line_at(lines: &[Line<'_>], known: usize, position: usize) -> usize {
    known
        + lines
            .get(known..)
            .unwrap_or_default()
            .iter()
            .take_while(|line| line.start <= position)
            .count()
}

pub struct Body<'a> {
    pub kind: &'static str,
    pub keyword: TokenSyntax<'a>,
    pub block: Syntax<'a>,
}

impl Body<'_> {
    pub fn check(
        &self,
        file: &File<'_>,
        lines: &CodeLines,
        levels: Levels,
        report: &mut Report<'_, '_>,
    ) {
        let left_brace = file.line_number(self.block.start_position());
        let right_brace = file.line_number(self.block.end_position_before_trailing_trivia());
        let count = lines.between(left_brace, right_brace);
        if let Some((severity, limit)) = levels.severity_above(count) {
            let kind = self.kind;
            report.at_with(
                self.keyword.start_position(),
                severity,
                format!(
                    "{kind} body should span {limit} lines or less excluding comments and \
                     whitespace: currently spans {count} lines"
                ),
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use crate::lint::tests::linted;

    #[test]
    fn a_body_on_one_line_counts_its_neighbours() {
        for (source, count) in [
            ("func a() {}", 1),
            ("func a() {}\n", 2),
            ("func a() {}\n// b\n", 1),
            ("func a() {\n}", 2),
            ("func a() {\n  b\n}", 1),
            (
                "func a() {\n  b // c\n\n  /* d\n  */\n  \"\"\"\n\n  \"\"\"\n}",
                4,
            ),
        ] {
            let found = linted("function_body_length", "warning: 0", source);
            let expected = format!("currently spans {count} lines");
            assert!(found[0].reason.ends_with(&expected), "{found:?}");
        }
    }
}
