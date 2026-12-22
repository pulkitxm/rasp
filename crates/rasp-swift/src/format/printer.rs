use super::buffer::PrettyPrintBuffer;
use super::comment::Comment;
use super::config::{Configuration, Indent};
use super::context::Context;
use super::lengths::{maximum_line_length, should_handle_comma_delimited_region, token_lengths};
use super::token::{
    BreakKind, GroupBreakStyle, NewlineBehavior, OpenBreakKind, PrinterControlKind, Token,
};
use super::verbatim::Verbatim;

pub fn are_tokens_balanced(tokens: &[Token<'_>]) -> bool {
    let (mut groups, mut breaks, mut contexts, mut regions) = (0_usize, 0_usize, 0_usize, 0_usize);
    for token in tokens {
        let (depth, is_start) = match token {
            Token::Open(_) => (&mut groups, true),
            Token::Close => (&mut groups, false),
            Token::Break { kind, .. } => match kind {
                BreakKind::Open(_) => (&mut breaks, true),
                BreakKind::Close { .. } => (&mut breaks, false),
                _ => continue,
            },
            Token::ContextualBreakingStart => (&mut contexts, true),
            Token::ContextualBreakingEnd => (&mut contexts, false),
            Token::CommaDelimitedRegionStart => (&mut regions, true),
            Token::CommaDelimitedRegionEnd { .. } => (&mut regions, false),
            _ => continue,
        };
        if is_start {
            *depth += 1;
        } else if *depth == 0 {
            return false;
        } else {
            *depth -= 1;
        }
    }
    breaks == 0
}

pub fn print(context: &Context<'_>, source: &str, tokens: &[Token<'_>]) -> String {
    let lengths = token_lengths(context.config, tokens);
    let mut printer = PrettyPrinter::new(context.config, source.len() + source.len() / 8);
    for (token, length) in tokens.iter().zip(lengths) {
        printer.print_token(token, length);
    }
    printer.output_buffer.into_output()
}

#[derive(Clone, Copy, Debug)]
struct ActiveOpenBreak {
    kind: OpenBreakKind,
    line_number: usize,
    contributes_continuation_indent: bool,
    contributes_block_indent: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum BreakingBehavior {
    Unset,
    Continuation,
    Maintain,
}

#[derive(Clone, Copy, Debug)]
struct ActiveBreakingContext {
    line_number: usize,
    contextual_breaking_behavior: BreakingBehavior,
}

#[derive(Debug)]
#[allow(
    clippy::struct_excessive_bools,
    reason = "each flag is an independent state of the printer"
)]
struct PrettyPrinter<'a> {
    configuration: &'a Configuration,
    maximum_line_length: usize,
    output_buffer: PrettyPrintBuffer,
    last_break: bool,
    force_break_stack: Vec<bool>,
    active_open_breaks: Vec<ActiveOpenBreak>,
    active_breaking_contexts: Vec<ActiveBreakingContext>,
    last_ended_breaking_context: Option<ActiveBreakingContext>,
    current_line_is_continuation: bool,
    continuation_stack: Vec<bool>,
    comma_delimited_region_stack: Vec<usize>,
    active_break_suppression_count: usize,
    allow_suppressed_discretionary_breaks: bool,
    should_override_break_suppression: bool,
}

impl<'a> PrettyPrinter<'a> {
    fn new(configuration: &'a Configuration, capacity: usize) -> Self {
        Self {
            configuration,
            maximum_line_length: maximum_line_length(configuration),
            output_buffer: PrettyPrintBuffer::new(
                configuration.maximum_blank_lines,
                configuration.tab_width,
                configuration.indentation,
                capacity,
            ),
            last_break: false,
            force_break_stack: vec![false],
            active_open_breaks: Vec::new(),
            active_breaking_contexts: Vec::new(),
            last_ended_breaking_context: None,
            current_line_is_continuation: false,
            continuation_stack: Vec::new(),
            comma_delimited_region_stack: Vec::new(),
            active_break_suppression_count: 0,
            allow_suppressed_discretionary_breaks: false,
            should_override_break_suppression: false,
        }
    }

    fn print_token(&mut self, token: &Token<'_>, length: usize) {
        match token {
            Token::ContextualBreakingStart => self.start_breaking_context(),
            Token::ContextualBreakingEnd => self.end_breaking_context(),
            Token::Open(style) => {
                let is_forced = (!self.can_fit(length) || self.last_break)
                    && *style == GroupBreakStyle::Consistent;
                self.force_break_stack.push(is_forced);
            }
            Token::Close => _ = self.force_break_stack.pop(),
            Token::Break {
                kind,
                size,
                newlines,
            } => self.print_break(*kind, *size, *newlines, length),
            Token::Space { size, .. } => self.print_space(*size),
            Token::Syntax(text) => {
                if !text.is_empty() {
                    self.last_break = false;
                    self.write(text);
                }
            }
            Token::Comment { comment, .. } => self.print_comment(comment),
            Token::Verbatim(verbatim) => self.print_verbatim(verbatim, length),
            Token::PrinterControl(kind) => self.control_printer(*kind),
            Token::CommaDelimitedRegionStart => {
                let line_number = self.open_close_break_compensating_line_number();
                self.comma_delimited_region_stack.push(line_number);
            }
            Token::CommaDelimitedRegionEnd {
                is_collection,
                has_trailing_comma,
                is_single_element,
            } => self.end_comma_delimited_region(
                *is_collection,
                *has_trailing_comma,
                *is_single_element,
            ),
        }
    }

    fn indentation_level(&self) -> usize {
        let from_breaks: usize = self
            .active_open_breaks
            .iter()
            .map(|open| {
                usize::from(open.contributes_block_indent)
                    + usize::from(open.contributes_continuation_indent)
            })
            .sum();
        from_breaks + usize::from(self.current_line_is_continuation)
    }

    fn current_indentation(&self) -> Vec<Indent> {
        vec![self.configuration.indentation; self.indentation_level()]
    }

    fn write(&mut self, text: &str) {
        if self.output_buffer.is_at_start_of_line() {
            self.output_buffer.indentation_level = self.indentation_level();
        }
        self.output_buffer.write(text);
    }

    const fn open_close_break_compensating_line_number(&self) -> usize {
        self.output_buffer.line_number() - self.output_buffer.is_at_start_of_line() as usize
    }

    const fn can_fit(&self, length: usize) -> bool {
        self.output_buffer.is_at_start_of_line()
            || length + self.output_buffer.column() <= self.maximum_line_length
    }

    fn start_breaking_context(&mut self) {
        self.active_breaking_contexts.push(ActiveBreakingContext {
            line_number: self.output_buffer.line_number(),
            contextual_breaking_behavior: BreakingBehavior::Unset,
        });
        self.last_ended_breaking_context = None;
    }

    fn end_breaking_context(&mut self) {
        let closed_context = self
            .active_breaking_contexts
            .pop()
            .expect("every breaking context that ends has started");
        self.last_ended_breaking_context =
            (!self.active_breaking_contexts.is_empty()).then_some(closed_context);
    }

    fn print_break(
        &mut self,
        kind: BreakKind,
        size: usize,
        newlines: NewlineBehavior,
        length: usize,
    ) {
        let mut must_break = self.force_break_stack.last().copied().unwrap_or(false);
        let mut is_continuation_if_break_fires = false;
        match kind {
            BreakKind::Open(open_kind) => self.open_break(open_kind, length, must_break),
            BreakKind::Close {
                must_break: close_must_break,
            } => {
                (must_break, is_continuation_if_break_fires) =
                    self.close_break(close_must_break, must_break);
            }
            BreakKind::Continue => is_continuation_if_break_fires = true,
            BreakKind::Same => {}
            BreakKind::Reset => must_break = self.current_line_is_continuation,
            BreakKind::Contextual => {
                (must_break, is_continuation_if_break_fires) =
                    self.contextual_break(length, must_break);
            }
        }

        let mut override_breaking_suppressed = false;
        match newlines {
            NewlineBehavior::Elective { .. } | NewlineBehavior::Escaped => {}
            NewlineBehavior::Soft { discretionary, .. } => {
                override_breaking_suppressed = self.should_override_break_suppression
                    || (discretionary && self.allow_suppressed_discretionary_breaks);
                must_break = true;
            }
            NewlineBehavior::Hard { .. } => {
                override_breaking_suppressed = true;
                must_break = true;
            }
        }

        let suppress_breaking =
            self.active_break_suppression_count > 0 && !override_breaking_suppressed;
        if !suppress_breaking && (must_break || !self.can_fit(length)) {
            self.current_line_is_continuation = is_continuation_if_break_fires;
            if newlines == NewlineBehavior::Escaped {
                self.output_buffer.enqueue_spaces(size);
                self.write("\\");
            }
            let should_indent_blank_lines = self.configuration.indent_blank_lines;
            if should_indent_blank_lines {
                self.output_buffer.indentation_level = self.indentation_level();
            }
            self.output_buffer
                .write_newlines(newlines, should_indent_blank_lines);
            self.last_break = true;
        } else {
            if self.output_buffer.is_at_start_of_line() {
                self.current_line_is_continuation = is_continuation_if_break_fires;
            }
            self.output_buffer.enqueue_spaces(size);
            self.last_break = false;
        }
        self.should_override_break_suppression = false;
    }

    fn open_break(&mut self, open_kind: OpenBreakKind, length: usize, must_break: bool) {
        let line_number = self.open_close_break_compensating_line_number();
        if open_kind == OpenBreakKind::Block
            && let Some(last_open_break) = self.active_open_breaks.last_mut()
            && last_open_break.line_number == line_number
        {
            last_open_break.contributes_block_indent = false;
        }
        let continuation_break_will_fire = open_kind == OpenBreakKind::Continuation
            && (self.output_buffer.is_at_start_of_line() || !self.can_fit(length) || must_break);
        self.active_open_breaks.push(ActiveOpenBreak {
            kind: open_kind,
            line_number,
            contributes_continuation_indent: self.current_line_is_continuation
                || continuation_break_will_fire,
            contributes_block_indent: open_kind == OpenBreakKind::Block,
        });
        self.continuation_stack
            .push(self.current_line_is_continuation);
        self.current_line_is_continuation = false;
    }

    fn close_break(&mut self, close_must_break: bool, is_forced: bool) -> (bool, bool) {
        let matching_open_break = self
            .active_open_breaks
            .pop()
            .expect("every close break has an open break");
        let opened_on_different_line =
            self.open_close_break_compensating_line_number() != matching_open_break.line_number;
        if matching_open_break.contributes_block_indent
            && matching_open_break.line_number == self.output_buffer.line_number()
            && let Some(last_active_open_break) = self.active_open_breaks.last_mut()
            && last_active_open_break.kind == OpenBreakKind::Block
        {
            last_active_open_break.contributes_block_indent = true;
        }

        let mut must_break = is_forced;
        if close_must_break {
            must_break = opened_on_different_line;
        } else if !self.can_fit(1) {
            must_break = true;
        } else {
            let matching_open_break_indented = matching_open_break.contributes_continuation_indent
                || matching_open_break.contributes_block_indent;
            self.current_line_is_continuation =
                matching_open_break_indented && opened_on_different_line;
        }

        let was_continuation_when_opened = self.continuation_stack.pop().unwrap_or(false)
            || matching_open_break.contributes_continuation_indent
            || (matching_open_break.kind == OpenBreakKind::Continuation
                && opened_on_different_line);
        self.current_line_is_continuation |= was_continuation_when_opened;
        (must_break, was_continuation_when_opened)
    }

    fn contextual_break(&mut self, length: usize, is_forced: bool) -> (bool, bool) {
        let line_number = self.output_buffer.line_number();
        let last_ended = self.last_ended_breaking_context.take();
        let mut must_break = is_forced;
        if let Some(last_breaking_context) = last_ended
            && self
                .configuration
                .line_break_around_multiline_expression_chain_components
        {
            must_break = last_breaking_context.line_number != line_number;
        }

        let will_fire = must_break || !self.can_fit(length);
        let mut is_continuation_if_break_fires = false;
        if let Some(active_context) = self.active_breaking_contexts.last_mut() {
            if will_fire
                && let Some(closed_context) = last_ended
                && active_context.contextual_breaking_behavior == BreakingBehavior::Unset
            {
                active_context.contextual_breaking_behavior =
                    if closed_context.line_number == line_number {
                        BreakingBehavior::Continuation
                    } else {
                        BreakingBehavior::Maintain
                    };
            }
            is_continuation_if_break_fires = active_context.contextual_breaking_behavior
                != BreakingBehavior::Maintain
                || self.current_line_is_continuation;
        }
        (must_break, is_continuation_if_break_fires)
    }

    fn print_space(&mut self, size: usize) {
        if self.configuration.indent_blank_lines && self.output_buffer.is_at_start_of_line() {
            self.write("");
        }
        self.output_buffer.enqueue_spaces(size);
    }

    fn print_comment(&mut self, comment: &Comment) {
        self.last_break = false;
        self.should_override_break_suppression = comment.kind.is_line();
        let text = comment.print(
            &self.current_indentation(),
            self.configuration.indent_blank_lines,
        );
        self.write(&text);
    }

    fn print_verbatim(&mut self, verbatim: &Verbatim, length: usize) {
        let text = verbatim.print(&self.current_indentation());
        self.output_buffer.write_verbatim(&text, length);
        self.last_break = false;
    }

    const fn control_printer(&mut self, kind: PrinterControlKind) {
        match kind {
            PrinterControlKind::DisableBreaking {
                allow_discretionary,
            } => {
                self.active_break_suppression_count += 1;
                if self.active_break_suppression_count == 1
                    || self.allow_suppressed_discretionary_breaks
                {
                    self.allow_suppressed_discretionary_breaks = allow_discretionary;
                }
            }
            PrinterControlKind::EnableBreaking => self.active_break_suppression_count -= 1,
        }
    }

    fn end_comma_delimited_region(
        &mut self,
        is_collection: bool,
        has_trailing_comma: bool,
        is_single_element: bool,
    ) {
        let start_line_number = self
            .comma_delimited_region_stack
            .pop()
            .expect("every comma delimited region that ends has started");
        let is_multiline = start_line_number != self.open_close_break_compensating_line_number();
        let should_write_comma =
            match should_handle_comma_delimited_region(self.configuration, is_collection) {
                Some(should_handle) => is_multiline && !is_single_element && should_handle,
                None => has_trailing_comma,
            };
        if should_write_comma {
            self.write(",");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::arena::Arena;
    use crate::format::comment::CommentKind;
    use crate::format::config::MultilineTrailingCommaBehavior;
    use crate::format::verbatim::IndentingBehavior;
    use crate::syntax::SyntaxKind;

    fn narrow() -> Configuration {
        Configuration {
            line_length: 12,
            ..Configuration::default()
        }
    }

    fn printed(configuration: &Configuration, tokens: &[Token<'_>]) -> String {
        assert!(are_tokens_balanced(tokens));
        let arena = Arena::new();
        let root = arena.root(arena.raw_layout(SyntaxKind::SourceFile, &[]));
        let context = Context::new(&arena, configuration, "", root, None);
        print(&context, "", tokens)
    }

    const HARD: Token<'static> = Token::break_newlines(BreakKind::Same, NewlineBehavior::HARD);

    const fn soft(count: usize) -> Token<'static> {
        Token::break_newlines(
            BreakKind::Same,
            NewlineBehavior::Soft {
                count,
                discretionary: true,
            },
        )
    }

    fn list(style: GroupBreakStyle) -> Vec<Token<'static>> {
        vec![
            Token::Syntax("f("),
            Token::brk(BreakKind::OPEN, 0),
            Token::Open(style),
            Token::Syntax("aaaa,"),
            Token::brk(BreakKind::Same, 1),
            Token::Syntax("bb,"),
            Token::brk(BreakKind::Same, 1),
            Token::Syntax("cccc"),
            Token::Close,
            Token::brk(BreakKind::CLOSE, 0),
            Token::Syntax(")"),
        ]
    }

    #[test]
    fn tokens_stay_on_one_line_while_they_fit() {
        let tokens = list(GroupBreakStyle::Consistent);
        let text = printed(&Configuration::default(), &tokens);
        assert_eq!(text, "f(aaaa, bb, cccc)");
    }

    #[test]
    fn groups_break_together_or_as_needed() {
        let consistent = printed(&narrow(), &list(GroupBreakStyle::Consistent));
        assert_eq!(consistent, "f(\n  aaaa,\n  bb,\n  cccc\n)");
        let inconsistent = printed(&narrow(), &list(GroupBreakStyle::Inconsistent));
        assert_eq!(inconsistent, "f(\n  aaaa, bb,\n  cccc\n)");
    }

    #[test]
    fn continuation_lines_are_indented_until_a_reset() {
        let tokens = [
            Token::Syntax("let a ="),
            Token::BREAK,
            Token::Syntax("bbbbbbb"),
            Token::BREAK,
            Token::Syntax("+ c"),
            Token::brk(BreakKind::Reset, 1),
            Token::Syntax("{"),
            Token::brk(BreakKind::OPEN, 1),
            Token::Syntax("d"),
            Token::brk(BreakKind::CLOSE, 1),
            Token::Syntax("}"),
        ];
        let text = printed(&narrow(), &tokens);
        assert_eq!(text, "let a =\n  bbbbbbb\n  + c\n{ d }");
    }

    #[test]
    fn blank_lines_are_limited() {
        let tokens = [Token::Syntax("a"), soft(4), Token::Syntax("b"), soft(1)];
        assert_eq!(printed(&narrow(), &tokens), "a\n\nb\n");
        let configuration = Configuration {
            maximum_blank_lines: 0,
            ..narrow()
        };
        assert_eq!(printed(&configuration, &tokens), "a\nb\n");
    }

    #[test]
    fn blank_lines_can_keep_their_indentation() {
        let tokens = [
            Token::Syntax("{"),
            Token::break_newlines(BreakKind::OPEN, NewlineBehavior::SOFT),
            Token::Syntax("a"),
            soft(2),
            Token::Syntax("b"),
            Token::break_newlines(BreakKind::CLOSE, NewlineBehavior::SOFT),
            Token::Syntax("}"),
        ];
        assert_eq!(printed(&narrow(), &tokens), "{\n  a\n\n  b\n}");
        let configuration = Configuration {
            indent_blank_lines: true,
            indentation: Indent::Tabs(1),
            ..narrow()
        };
        assert_eq!(printed(&configuration, &tokens), "{\n\ta\n\t\n\tb\n}");
    }

    #[test]
    fn trailing_commas_follow_the_line_breaks() {
        let region = |is_collection, has_trailing_comma, newlines| {
            [
                Token::Syntax("["),
                Token::break_newlines(BreakKind::OPEN, newlines),
                Token::CommaDelimitedRegionStart,
                Token::Syntax("a,"),
                Token::brk(BreakKind::Same, 1),
                Token::Syntax("b"),
                Token::CommaDelimitedRegionEnd {
                    is_collection,
                    has_trailing_comma,
                    is_single_element: false,
                },
                Token::break_newlines(BreakKind::CLOSE, newlines),
                Token::Syntax("]"),
            ]
        };
        let (elective, soft) = (NewlineBehavior::ELECTIVE, NewlineBehavior::SOFT);
        let kept = narrow();
        assert_eq!(printed(&kept, &region(true, true, elective)), "[ a, b ]");
        assert_eq!(printed(&kept, &region(true, false, soft)), "[\n  a, b,\n]");
        assert_eq!(printed(&kept, &region(false, true, soft)), "[\n  a, b,\n]");
        let never = Configuration {
            multiline_trailing_comma_behavior: MultilineTrailingCommaBehavior::NeverUsed,
            ..narrow()
        };
        assert_eq!(printed(&never, &region(false, true, soft)), "[\n  a, b\n]");
    }

    #[test]
    fn suppressed_breaks_only_fire_after_line_comments() {
        let suppressed = |token: Token<'static>| {
            let newlines = Token::break_newlines(BreakKind::Same, NewlineBehavior::SOFT);
            let disable = PrinterControlKind::DisableBreaking {
                allow_discretionary: false,
            };
            [
                Token::PrinterControl(disable),
                token,
                newlines,
                Token::Syntax("b"),
                Token::PrinterControl(PrinterControlKind::EnableBreaking),
                HARD,
            ]
        };
        assert_eq!(printed(&narrow(), &suppressed(Token::Syntax("a"))), "a b\n");
        let comment = Token::Comment {
            comment: Comment::new(CommentKind::Line, None, "// a"),
            was_end_of_line: false,
        };
        assert_eq!(printed(&narrow(), &suppressed(comment)), "// a\nb\n");
    }

    #[test]
    fn contextual_breaks_follow_the_first_component() {
        let chain = |name| {
            [
                Token::ContextualBreakingStart,
                Token::ContextualBreakingStart,
                Token::Syntax(name),
                Token::ContextualBreakingEnd,
                Token::brk(BreakKind::Contextual, 0),
                Token::Syntax(".cccccc"),
                Token::ContextualBreakingEnd,
            ]
        };
        assert_eq!(printed(&narrow(), &chain("aaa")), "aaa.cccccc");
        assert_eq!(printed(&narrow(), &chain("aaaaaaa")), "aaaaaaa\n  .cccccc");
    }

    #[test]
    fn verbatim_text_takes_the_indentation() {
        let tokens = [
            Token::Syntax("{"),
            Token::break_newlines(BreakKind::OPEN, NewlineBehavior::SOFT),
            Token::Verbatim(Verbatim::new("a\n  b", IndentingBehavior::FirstLine)),
            Token::break_newlines(BreakKind::CLOSE, NewlineBehavior::SOFT),
            Token::Syntax("}"),
        ];
        assert_eq!(printed(&narrow(), &tokens), "{\n  a\n  b\n}");
    }

    #[test]
    fn unbalanced_tokens_are_found() {
        for token in [
            Token::Close,
            Token::brk(BreakKind::CLOSE, 0),
            Token::brk(BreakKind::OPEN, 0),
            Token::ContextualBreakingEnd,
        ] {
            assert!(!are_tokens_balanced(&[token]));
        }
    }
}
