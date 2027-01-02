mod exemption;
mod string_split;

use rustc_hash::FxHashMap;

use crate::ast::{LocKey, Node};
use crate::config::Value;
use crate::cop::{Cop, CopDef, Cx};
use crate::cops::shared::allowed_pattern::AllowedPatterns;
use crate::cops::shared::element_line_breaks::heredocs;
use crate::cops::shared::endless_method::correct_to_multiline;
use crate::cops::shared::line_breakable::{LineBreakable, is_compact_array_enforced};
use crate::cops::shared::line_length::{indentation_difference, line_length};
use crate::directive::{Directive, before_directive};
use crate::kind::Kind;
use crate::rewriter::Corrector;
use crate::source::{Range, RubyStr};
use crate::util::{signed, spaces};

use exemption::{Exemption, Exemptions};

pub static COP: CopDef = CopDef {
    kinds: &[
        Kind::Numblock,
        Kind::Itblock,
        Kind::Defs,
        Kind::Csend,
        Kind::Send,
        Kind::Block,
        Kind::Str,
        Kind::Dstr,
        Kind::Array,
        Kind::Hash,
        Kind::Def,
    ],
    autocorrect: true,
    incompatible: &[
        "Style/MethodCallWithArgsParentheses",
        "Style/MethodDefParentheses",
    ],
    make: |cx| {
        Box::new(LineLength {
            max: cx.config.int("Max").and_then(|max| max.try_into().ok()),
            split_strings: cx.config.truthy("SplitStrings"),
            ..LineLength::default()
        })
    },
    ..CopDef::new("Layout/LineLength")
};

crate::regexes! {
    RBS_ANNOTATION = r"\A(?:#:|#\[.+\]|#\|)";
}

#[derive(Default)]
struct LineLength<'a> {
    max: Option<usize>,
    split_strings: bool,
    breakable: LineBreakable,
    breaks: FxHashMap<usize, Range<'a>>,
    delimiters: FxHashMap<usize, &'a str>,
    strings: FxHashMap<usize, Node<'a>>,
    endless_methods: FxHashMap<usize, Node<'a>>,
    heredoc_openers: FxHashMap<usize, usize>,
}

struct LineCheck<'a, 'c> {
    cx: &'c Cx<'a>,
    max: usize,
    patterns: AllowedPatterns,
    exemptions: Exemptions,
    heredocs: Vec<std::ops::Range<usize>>,
    allow_directives: bool,
    allow_annotations: bool,
}

fn first_character_after(range: Range<'_>) -> Range<'_> {
    range.end().resize(1)
}

fn break_after_block_start<'a>(block: Node<'a>) -> Option<Range<'a>> {
    let start = if block.has_arguments() && !block.is_lambda() {
        block.args_node()?.loc_end()?
    } else {
        block.loc_begin()?
    };
    Some(first_character_after(start))
}

impl<'a> LineLength<'a> {
    fn is_after_heredoc_opener(&self, line: usize, position: usize) -> bool {
        self.heredoc_openers
            .get(&line)
            .is_some_and(|&opener| opener < position)
    }

    fn find_semicolons(&mut self, cx: &Cx<'a>) {
        for token in cx.tokens.iter().filter(|token| token.is_semicolon()) {
            let semicolon = token.range(cx.src);
            let next = first_character_after(semicolon);
            if next.same_line(semicolon)
                && !matches!(next.source(), "\r" | "\n" | ";")
                && !self.is_after_heredoc_opener(next.line(), next.begin_pos())
            {
                self.breaks.entry(next.line()).or_insert(next);
            }
        }
    }

    fn check_block(&mut self, node: Node<'a>) {
        let line = node.first_line();
        if !node.is_single_line() || self.delimiters.contains_key(&line) {
            return;
        }
        if let Some(range) = break_after_block_start(node)
            && !self.is_after_heredoc_opener(range.line(), range.begin_pos())
        {
            self.breaks.insert(line, range);
        }
    }

    fn check_string(&mut self, node: Node<'a>, max: usize) {
        let line = node.first_line();
        if !self.split_strings
            || self.breaks.contains_key(&line)
            || !node.is_single_line()
            || node.is_heredoc()
            || node
                .parent()
                .is_some_and(|parent| parent.is_any(&[Kind::Pair, Kind::Kwoptarg, Kind::Array]))
            || self.is_after_heredoc_opener(line, node.begin_pos())
        {
            return;
        }
        let Some(delimiter) = string_split::delimiter(node) else {
            return;
        };
        let position = if node.is(Kind::Str) {
            string_split::break_position(node, node.src(), max)
        } else if node.child_nodes().count() == 1 {
            None
        } else {
            string_split::interpolation_break(node, max)
        };
        let Some(position) = position else {
            return;
        };
        self.breaks
            .insert(line, node.range().with_begin(position).resize(1));
        self.delimiters.insert(line, delimiter);
        if node.is(Kind::Str) {
            self.strings.insert(line, node);
        }
    }

    fn check_elements(&mut self, node: Node<'a>, cx: &Cx<'a>, max: usize) {
        let Some(element) = self.breakable.breakable_node(cx, node, max) else {
            return;
        };
        if node.is(Kind::Array)
            && node.is_square_brackets()
            && node.node(0).is_some_and(|first| first.same(element))
            && element.source().starts_with('[')
            && is_compact_array_enforced(cx)
        {
            return;
        }
        let line = element.first_line();
        if !self.is_after_heredoc_opener(line, element.begin_pos()) {
            self.breaks.entry(line).or_insert_with(|| element.range());
        }
    }

    fn check_line(&self, check: &LineCheck<'a, '_>, line: usize, text: &'a str) {
        let (cx, max) = (check.cx, signed(check.max));
        let length = line_length(cx, text);
        if length <= max || check.is_allowed(line, text) {
            return;
        }
        if let Some(&node) = self.endless_methods.get(&line) {
            let at = check.excess(line, text, None);
            cx.add(at, check.message(length), |fix| {
                self.correct_endless_method(cx, node, fix);
            });
            return;
        }
        let comment = cx.comment_at_line(line);
        if check.allow_annotations
            && comment.is_some_and(|comment| RBS_ANNOTATION.is_match(comment.text()))
        {
            return;
        }
        if check.allow_directives
            && comment.is_some_and(|comment| Directive::new(comment).mode.is_some())
        {
            let length = signed(before_directive(cx.src, text).rstrip().char_len());
            if length > max {
                self.report(check, line, check.range(line, max, length), length);
            }
            return;
        }
        if let Exemption::Until(range) = check.exemptions.check(cx, text, max) {
            self.report(check, line, check.excess(line, text, range), length);
        }
    }

    fn report(&self, check: &LineCheck<'a, '_>, line: usize, at: Range<'a>, length: i64) {
        check.cx.add(at, check.message(length), |fix| {
            let Some(&range) = self.breaks.get(&line) else {
                return;
            };
            let Some(delimiter) = self.delimiters.get(&line) else {
                fix.insert_before(range, "\n");
                return;
            };
            let breaks = match self.strings.get(&line) {
                Some(&node) => string_split::following_breaks(
                    node,
                    range.begin_pos(),
                    delimiter,
                    check.max,
                    check.cx.ruby,
                ),
                None => vec![range.begin_pos()],
            };
            for position in breaks {
                fix.insert_before(
                    check.cx.range(position, position + 1),
                    format!("{delimiter} \\\n{delimiter}"),
                );
            }
        });
    }

    fn correct_endless_method(&self, cx: &Cx<'a>, node: Node<'a>, fix: &mut Corrector<'a>) {
        let style = cx.all.for_enabled_cop("Style/EndlessMethod");
        if style.str("EnforcedStyle") == Some("require_always") {
            correct_endless_method_block(node, fix);
        } else if !self.has_heredoc_after_method(node) {
            correct_to_multiline(cx, fix, node);
        }
    }

    fn has_heredoc_after_method(&self, node: Node<'a>) -> bool {
        node.body().is_some_and(|body| {
            self.is_after_heredoc_opener(node.first_line(), body.begin_pos())
                || self.is_after_heredoc_opener(node.last_line(), node.end_pos())
        })
    }
}

fn correct_endless_method_block<'a>(node: Node<'a>, fix: &mut Corrector<'a>) {
    let Some(block) = node.body().filter(|body| {
        body.is_any_block()
            && body.is_braces()
            && body.is_single_line()
            && body
                .receiver()
                .is_none_or(|receiver| heredocs(receiver).next().is_none())
    }) else {
        return;
    };
    let (Some(body), Some(call)) = (block.body(), block.send_node()) else {
        return;
    };
    let arguments = block
        .args_node()
        .filter(|_| block.has_arguments())
        .map_or_else(String::new, |args| format!(" {}", args.source()));
    let indentation = spaces(node.column());
    fix.replace(
        block,
        format!(
            "{} do{arguments}\n{indentation}  {}\n{indentation}end",
            call.source(),
            body.source()
        ),
    );
}

impl<'a, 'c> LineCheck<'a, 'c> {
    fn new(cx: &'c Cx<'a>, max: usize) -> Self {
        let directives = cx
            .config
            .get("IgnoreCopDirectives")
            .filter(|value| **value != Value::Nil)
            .or_else(|| cx.config.get("AllowCopDirectives"));
        Self {
            cx,
            max,
            patterns: AllowedPatterns::new(cx),
            exemptions: Exemptions::new(cx),
            heredocs: allowed_heredocs(cx),
            allow_directives: directives.is_some_and(Value::truthy),
            allow_annotations: cx.config.truthy("AllowRBSInlineAnnotation"),
        }
    }

    fn is_allowed(&self, line: usize, text: &str) -> bool {
        self.patterns.matches(self.cx, text)
            || (line == 1 && text.starts_with("#!"))
            || self.heredocs.iter().any(|lines| lines.contains(&line))
    }

    fn message(&self, length: i64) -> String {
        format!("Line is too long. [{length}/{}]", self.max)
    }

    fn range(&self, line: usize, begin: i64, end: i64) -> Range<'a> {
        let start = self.cx.src.line_start(line);
        let position = |column: i64| start + usize::try_from(column).unwrap_or(0);
        self.cx.range(position(begin), position(end.max(begin)))
    }

    fn excess(&self, line: usize, text: &str, exempt: Option<std::ops::Range<i64>>) -> Range<'a> {
        let max = signed(self.max);
        let begin = exempt.filter(|range| range.start < max).map_or_else(
            || (max - indentation_difference(self.cx, text)).max(0),
            |range| range.end,
        );
        self.range(line, begin, line_length(self.cx, text))
    }
}

fn allowed_heredocs<'a>(cx: &Cx<'a>) -> Vec<std::ops::Range<usize>> {
    let allowed = cx.config.get("AllowHeredoc");
    let is_allowed = |delimiter: &str| match allowed {
        Some(Value::Bool(allowed)) => *allowed,
        Some(Value::Str(text)) => text.contains(delimiter),
        Some(value) => value.strings().iter().any(|text| text == delimiter),
        None => false,
    };
    cx.root
        .into_iter()
        .flat_map(heredocs)
        .filter_map(|node| {
            let body = node.loc(LocKey::HeredocBody)?;
            let end = node.loc(LocKey::HeredocEnd)?;
            is_allowed(end.source().strip_ws()).then(|| body.line()..body.last_line())
        })
        .collect()
}

impl<'a> Cop<'a> for LineLength<'a> {
    fn on_new_investigation(&mut self, cx: &Cx<'a>) {
        for heredoc in cx.root.into_iter().flat_map(heredocs) {
            let position = heredoc.begin_pos();
            self.heredoc_openers
                .entry(heredoc.first_line())
                .and_modify(|first| *first = position.min(*first))
                .or_insert(position);
        }
        self.find_semicolons(cx);
    }

    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        let Some(max) = self.max.filter(|_| node.expr().is_some()) else {
            return;
        };
        match node.kind() {
            Kind::Block | Kind::Numblock | Kind::Itblock => self.check_block(node),
            Kind::Str | Kind::Dstr => self.check_string(node, max),
            Kind::Def | Kind::Defs if node.is_endless() => {
                self.endless_methods.insert(node.first_line(), node);
            }
            _ => self.check_elements(node, cx, max),
        }
    }

    fn on_investigation_end(&mut self, cx: &Cx<'a>) {
        let Some(check) = self.max.map(|max| LineCheck::new(cx, max)) else {
            return;
        };
        for (line, text) in cx.lines() {
            self.check_line(&check, line, text);
        }
    }
}
