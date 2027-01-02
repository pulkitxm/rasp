use rustc_hash::FxHashMap;

use crate::syntax::{
    CodeBlockItemSyntax, MemberBlockItemSyntax, SourceFileSyntax, Syntax, SyntaxVisitor,
    TokenSyntax, Trivia, TriviaPiece, VisitorContinueKind, walk,
};

pub(crate) const NODE_DIRECTIVE: &str = "swift-format-ignore";
pub(crate) const FILE_DIRECTIVE: &str = "swift-format-ignore-file";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct SourceRange {
    start: usize,
    end: usize,
}

impl SourceRange {
    const fn contains(self, position: usize) -> bool {
        self.start <= position && self.end >= position
    }
}

#[derive(Clone, Debug, Default)]
pub struct RuleMask {
    file_length: usize,
    all_rules_ignored_ranges: Vec<SourceRange>,
    rule_map: FxHashMap<String, Vec<SourceRange>>,
}

impl RuleMask {
    pub fn new(node: Syntax<'_>, source: &str) -> Self {
        let mut collector = RuleStatusCollectionVisitor {
            mask: Self {
                file_length: source.len(),
                ..Self::default()
            },
        };
        if source.contains(NODE_DIRECTIVE) {
            walk(&mut collector, node);
        }
        collector.mask
    }

    pub fn is_empty(&self) -> bool {
        self.all_rules_ignored_ranges.is_empty() && self.rule_map.is_empty()
    }

    pub fn is_disabled(&self, rule: &str, position: usize) -> bool {
        let position = position.min(self.file_length);
        let is_ignored = |ranges: &[SourceRange]| ranges.iter().any(|r| r.contains(position));
        is_ignored(&self.all_rules_ignored_ranges)
            || self
                .rule_map
                .get(rule)
                .is_some_and(|ranges| is_ignored(ranges))
    }
}

#[derive(Debug, PartialEq, Eq)]
enum RuleStatusDirectiveMatch<'a> {
    All,
    Subset(Vec<&'a str>),
}

struct RuleStatusCollectionVisitor {
    mask: RuleMask,
}

impl<'a> SyntaxVisitor<'a> for RuleStatusCollectionVisitor {
    fn visit(&mut self, node: Syntax<'a>) -> VisitorContinueKind {
        let is_file = node.is::<SourceFileSyntax>();
        if !is_file && !node.is::<CodeBlockItemSyntax>() && !node.is::<MemberBlockItemSyntax>() {
            return VisitorContinueKind::VisitChildren;
        }
        let Some(first_token) = node.first_token() else {
            return VisitorContinueKind::VisitChildren;
        };
        if is_file {
            let range = SourceRange {
                start: node.position(),
                end: node.end_position(),
            };
            self.append_rule_status(first_token, range, FILE_DIRECTIVE)
        } else {
            let range = SourceRange {
                start: node.start_position(),
                end: node.end_position_before_trailing_trivia(),
            };
            self.append_rule_status(first_token, range, NODE_DIRECTIVE)
        }
    }
}

impl RuleStatusCollectionVisitor {
    fn append_rule_status(
        &mut self,
        token: TokenSyntax<'_>,
        range: SourceRange,
        directive: &str,
    ) -> VisitorContinueKind {
        let trivia = token.raw_token().leading;
        for comment in lone_line_comments(trivia, || token.previous_token().is_none()) {
            match rule_status_directive_match(comment, directive) {
                None => {}
                Some(RuleStatusDirectiveMatch::All) => {
                    self.mask.all_rules_ignored_ranges.push(range);
                    return VisitorContinueKind::SkipChildren;
                }
                Some(RuleStatusDirectiveMatch::Subset(names)) => {
                    for name in names {
                        let ranges = self.mask.rule_map.entry(name.to_owned());
                        ranges.or_default().push(range);
                    }
                }
            }
        }
        VisitorContinueKind::VisitChildren
    }
}

pub(crate) fn directives_of(token: TokenSyntax<'_>) -> Vec<&str> {
    let trivia = token.raw_token().leading;
    lone_line_comments(trivia, || token.previous_token().is_none())
        .into_iter()
        .filter(|comment| rule_status_directive_match(comment, NODE_DIRECTIVE).is_some())
        .collect()
}

fn rule_status_directive_match<'a>(
    text: &'a str,
    directive: &str,
) -> Option<RuleStatusDirectiveMatch<'a>> {
    let after_directive = text
        .trim_start()
        .strip_prefix("//")?
        .trim_start()
        .strip_prefix(directive)?;
    if after_directive.is_empty() {
        return Some(RuleStatusDirectiveMatch::All);
    }
    let rule_names = after_directive.trim_start().strip_prefix(':')?.trim_start();
    if rule_names.is_empty() || rule_names.contains(is_newline) {
        return None;
    }
    let names = rule_names
        .split(',')
        .map(trimming_whitespaces)
        .filter(|name| !name.is_empty())
        .collect();
    Some(RuleStatusDirectiveMatch::Subset(names))
}

const fn is_newline(c: char) -> bool {
    matches!(c, '\n'..='\r' | '\u{85}' | '\u{2028}' | '\u{2029}')
}

fn trimming_whitespaces(text: &str) -> &str {
    text.trim_matches(|c: char| c.is_whitespace() && !is_newline(c))
}

fn lone_line_comments(trivia: Trivia<'_>, is_first_token: impl FnOnce() -> bool) -> Vec<&str> {
    let mut current_comment = None;
    let mut line_comments = Vec::new();
    for piece in trivia.iter().rev() {
        match piece {
            TriviaPiece::LineComment(text) => current_comment = Some(*text),
            TriviaPiece::Spaces(_) | TriviaPiece::Tabs(_) => {}
            piece if piece.is_newline() => line_comments.extend(current_comment.take()),
            _ => current_comment = None,
        }
    }
    if current_comment.is_some() && is_first_token() {
        line_comments.extend(current_comment);
    }
    line_comments.reverse();
    line_comments
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::arena::Arena;
    use crate::syntax::{SyntaxKind, SyntaxNode, TokenKind};

    fn node_match(text: &str) -> Option<RuleStatusDirectiveMatch<'_>> {
        rule_status_directive_match(text, NODE_DIRECTIVE)
    }

    #[test]
    fn directive_without_names_ignores_every_rule() {
        let all = Some(RuleStatusDirectiveMatch::All);
        assert_eq!(node_match("// swift-format-ignore"), all);
        assert_eq!(node_match("//swift-format-ignore"), all);
        assert_eq!(node_match("// swift-format-ignore "), None);
        assert_eq!(node_match("// swift-format-ignore-file"), None);
        assert_eq!(node_match("/// swift-format-ignore"), None);
        assert_eq!(node_match("// please swift-format-ignore"), None);
        let file = rule_status_directive_match("// swift-format-ignore-file", FILE_DIRECTIVE);
        assert_eq!(file, all);
    }

    #[test]
    fn directive_with_names_ignores_those_rules() {
        let subset = |names: &[&'static str]| Some(RuleStatusDirectiveMatch::Subset(names.into()));
        assert_eq!(
            node_match("// swift-format-ignore: A, B ,,C"),
            subset(&["A", "B", "C"])
        );
        assert_eq!(node_match("// swift-format-ignore  :A"), subset(&["A"]));
        assert_eq!(node_match("// swift-format-ignore: ,"), subset(&[]));
        assert_eq!(node_match("// swift-format-ignore:"), None);
    }

    #[test]
    fn only_comments_alone_on_their_line_count() {
        let trivia = [
            TriviaPiece::LineComment("// a"),
            TriviaPiece::Newlines(1),
            TriviaPiece::Spaces(2),
            TriviaPiece::LineComment("// b"),
            TriviaPiece::Newlines(1),
            TriviaPiece::BlockComment("/* */"),
            TriviaPiece::LineComment("// c"),
            TriviaPiece::Newlines(1),
        ];
        assert_eq!(lone_line_comments(&trivia, || false), ["// b"]);
        assert_eq!(lone_line_comments(&trivia, || true), ["// a", "// b"]);
    }

    #[test]
    fn ranges_cover_the_annotated_item_only() {
        let arena = Arena::new();
        let item = |leading: &[TriviaPiece<'static>], text| {
            let leading = arena.slice(leading);
            let token = arena.token(TokenKind::Identifier, text, leading, &[]);
            arena.raw_layout(
                SyntaxKind::CodeBlockItem,
                &[Some(token.syntax().raw()), None],
            )
        };
        let comment = "// swift-format-ignore: Rule";
        let first = item(
            &[TriviaPiece::LineComment(comment), TriviaPiece::Newlines(1)],
            "ab",
        );
        let second = item(&[TriviaPiece::Newlines(1)], "cd");
        let list = arena.raw_layout(SyntaxKind::CodeBlockItemList, &[Some(first), Some(second)]);
        let root = arena.root(list);
        let mask = RuleMask::new(root, &root.description());
        let start = comment.len() + 1;
        assert!(!mask.is_disabled("Rule", start - 1));
        assert!(mask.is_disabled("Rule", start));
        assert!(mask.is_disabled("Rule", start + 2));
        assert!(!mask.is_disabled("Rule", start + 3));
        assert!(!mask.is_disabled("Other", start));
    }
}
