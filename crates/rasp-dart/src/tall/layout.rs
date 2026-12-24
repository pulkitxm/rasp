use super::output::Sink;
use super::piece::{
    CaseExpression, Chain, Constructor, IfCase, Kind, List, ListElement, OldAssign, PieceId,
    Pieces, PrimaryType, Slice, Text, TypeBody, Variable,
};
use super::solver::{Root, Solution, Solver};
use super::state::*;

#[derive(Clone, Copy)]
struct IndentLevel {
    indent: Indent,
    spaces: u32,
    collapsible: u32,
}

pub(super) struct Layout<'s, 'a, S: Sink> {
    solver: &'s mut Solver<'a>,
    pieces: &'a Pieces,
    sink: &'s mut S,
    pub solution: Solution,
    stamp: u32,
    root: PieceId,
    page_width: u32,
    indents: Vec<IndentLevel>,
    pending_whitespace: Whitespace,
    pending_indent: u32,
    column: u32,
    soft_characters: u32,
    shape: Shape,
    mode: ShapeMode,
    found_line_to_expand: bool,
    unsolved: Vec<PieceId>,
    unsolved_on_line: usize,
    line_pieces: Vec<PieceId>,
}

impl<'s, 'a, S: Sink> Layout<'s, 'a, S> {
    pub fn new(
        solver: &'s mut Solver<'a>,
        root: Root,
        solution: Solution,
        sink: &'s mut S,
    ) -> Self {
        let stamp = solver.activate(&solution);
        let mut indents = Vec::with_capacity(16);
        indents.push(IndentLevel {
            indent: Indent::None,
            spaces: root.indent,
            collapsible: 0,
        });
        if root.subsequent_indent > root.indent {
            indents.push(IndentLevel {
                indent: Indent::None,
                spaces: root.subsequent_indent,
                collapsible: 0,
            });
        }
        Self {
            pieces: solver.pieces,
            page_width: u32::try_from(solver.style.page_width).unwrap_or(u32::MAX),
            solver,
            sink,
            solution,
            stamp,
            root: root.piece,
            indents,
            pending_whitespace: Whitespace::None,
            pending_indent: root.indent,
            column: root.indent,
            soft_characters: 0,
            shape: Shape::Inline,
            mode: ShapeMode::Merge,
            found_line_to_expand: false,
            unsolved: Vec::new(),
            unsolved_on_line: 0,
            line_pieces: Vec::new(),
        }
    }

    pub fn run(mut self) -> Solution {
        self.format_inline(self.root);
        self.finish_line();
        self.solution
    }

    fn bound_state(&self, piece: PieceId) -> Option<State> {
        self.solver.bound_state(self.stamp, piece)
    }

    pub fn bind(&mut self, piece: PieceId, state: State) {
        if self.solution.is_dead_end {
            return;
        }
        match self.bound_state(piece) {
            None => {
                self.solution.cost += self.pieces.kind(piece).state_cost(state);
                self.solution.bindings.push((piece, state));
                self.solver.set_state(self.stamp, piece, state);
                let pieces = self.pieces;
                pieces.constraints(piece, state, &mut |other, state| self.bind(other, state));
                for &child in pieces.children(piece) {
                    if self.solution.is_dead_end {
                        break;
                    }
                    if pieces.allowed_shapes(piece, state, child) == Shapes::INLINE {
                        self.constrain_offspring(child);
                    }
                }
            }
            Some(bound) if bound != state => self.fail(),
            Some(_) => {}
        }
    }

    fn fail(&mut self) {
        self.solution.is_dead_end = true;
        self.solution.is_valid = false;
    }

    fn constrain_offspring(&mut self, piece: PieceId) {
        for &offspring in self.pieces.offspring(piece) {
            if self.solution.is_dead_end {
                break;
            }
            let meta = self.pieces.meta(offspring);
            if let Some(state) = self.bound_state(offspring) {
                if meta.hard_newline || state != UNSPLIT {
                    self.fail();
                }
            } else if meta.hard_newline {
                self.fail();
            } else {
                self.bind(offspring, UNSPLIT);
            }
        }
    }

    fn write(&mut self, text: &str, width: u32, soft: bool) {
        self.flush_whitespace();
        if S::EMITS {
            self.sink.write(text);
        }
        self.column += width;
        if soft {
            self.soft_characters += width;
        } else {
            self.soft_characters = 0;
        }
        if !self.found_line_to_expand && self.unsolved_on_line < self.unsolved.len() {
            self.line_pieces
                .extend_from_slice(&self.unsolved[self.unsolved_on_line..]);
            self.unsolved_on_line = self.unsolved.len();
        }
    }

    fn write_text(&mut self, text: &Text, soft: bool) {
        let pieces = self.pieces;
        let slice = |start: u32, end: u32| {
            if S::EMITS {
                &pieces.text[start as usize..end as usize]
            } else {
                ""
            }
        };
        let is_multiline = !text.rest.is_empty();
        if is_multiline {
            self.mode = ShapeMode::BeforeHeadline;
        }
        let first = text.first;
        self.write(slice(first.start, first.end), first.width, soft);
        if is_multiline {
            self.mode = ShapeMode::AfterHeadline;
        }
        for line in &text.rest {
            self.apply_newline_to_shape(Shape::Other);
            self.pending_indent = 0;
            self.pending_whitespace = self.pending_whitespace.max(Whitespace::Newline);
            self.write(slice(line.start, line.end), line.width, soft);
        }
    }

    fn current_indent(&self) -> IndentLevel {
        self.indents.last().copied().unwrap_or(IndentLevel {
            indent: Indent::None,
            spaces: 0,
            collapsible: 0,
        })
    }

    fn push_level(&mut self, indent: Indent, spaces: u32, collapsible: u32) {
        self.indents.push(IndentLevel {
            indent,
            spaces,
            collapsible,
        });
    }

    fn push_indent(&mut self, indent: Indent) {
        let parent = self.current_indent();
        let spaces = indent.spaces();
        if self.solver.style.is_3_7 {
            let added = if parent.collapsible == spaces {
                0
            } else {
                spaces
            };
            self.push_level(Indent::None, parent.spaces + added, 0);
            return;
        }
        let added = match (parent.indent, indent) {
            (Indent::Assignment, Indent::Infix)
            | (Indent::ControlFlowClause, Indent::Expression | Indent::Infix) => 0,
            _ => spaces,
        };
        self.push_level(indent, parent.spaces + added, 0);
    }

    fn push_collapsible_indent(&mut self) {
        if !self.solver.style.is_3_7 {
            self.push_indent(Indent::ControlFlowClause);
            return;
        }
        let parent = self.current_indent();
        let spaces = Indent::Expression.spaces();
        if parent.collapsible == spaces {
            self.push_level(Indent::None, parent.spaces, 0);
        } else {
            self.push_level(Indent::None, parent.spaces + spaces, spaces);
        }
    }

    fn pop_indent(&mut self) {
        self.indents.pop();
    }

    fn split_if(&mut self, condition: bool) {
        self.whitespace(if condition {
            Whitespace::Newline
        } else {
            Whitespace::Space
        });
    }

    fn space(&mut self) {
        self.whitespace(Whitespace::Space);
    }

    fn newline(&mut self) {
        self.whitespace(Whitespace::Newline);
    }

    fn whitespace(&mut self, whitespace: Whitespace) {
        if whitespace.has_newline() {
            self.apply_newline_to_shape(Shape::Other);
            self.pending_indent = self.current_indent().spaces;
        }
        self.pending_whitespace = self.pending_whitespace.max(whitespace);
    }

    fn flush_whitespace(&mut self) {
        match std::mem::replace(&mut self.pending_whitespace, Whitespace::None) {
            Whitespace::None => {}
            Whitespace::Space => {
                if S::EMITS {
                    self.sink.write(" ");
                }
                self.column += 1;
                self.soft_characters += 1;
            }
            pending => {
                self.finish_line();
                self.column = self.pending_indent;
                self.soft_characters = 0;
                self.sink
                    .newline(pending == Whitespace::BlankLine, self.column);
            }
        }
    }

    fn finish_line(&mut self) {
        let overflow = self.column.saturating_sub(self.page_width);
        if overflow > 0 {
            let soft = self.soft_characters;
            self.solution.overflow += if self.solver.style.uses_soft_overflow() && soft > 0 {
                overflow.saturating_sub(soft) + 1
            } else {
                overflow
            };
        }
        if self.found_line_to_expand {
            return;
        }
        if !self.line_pieces.is_empty() && (overflow > 0 || !self.solution.is_valid) {
            self.solution.expandable = std::mem::take(&mut self.line_pieces);
            self.found_line_to_expand = true;
        } else {
            self.line_pieces.clear();
            self.unsolved_on_line = 0;
        }
    }

    fn apply_newline_to_shape(&mut self, shape: Shape) {
        self.shape = match self.mode {
            ShapeMode::Merge => self.shape.merge(shape),
            ShapeMode::Block => Shape::Block,
            ShapeMode::BeforeHeadline | ShapeMode::Other => Shape::Other,
            ShapeMode::AfterHeadline if self.shape == Shape::Inline => Shape::Headline,
            ShapeMode::AfterHeadline => self.shape,
        };
    }

    fn separate(&mut self, piece: PieceId) {
        let root = Root {
            piece,
            state: self.bound_state(piece),
            indent: self.pending_indent,
            subsequent_indent: self.current_indent().spaces,
        };
        let solved = self.solver.find(root);
        self.pending_indent = 0;
        self.flush_whitespace();
        self.solution.overflow += solved.overflow;
        self.solution.subtree_cost += solved.cost;
        self.sink.write_solved(self.solver, root, solved);
    }

    fn format_inline(&mut self, piece: PieceId) {
        let mut state = self.bound_state(piece);
        let mut is_unsolved = !S::EMITS && state.is_none() && self.pieces.is_stateful(piece);
        if is_unsolved && !self.solver.style.pins_by_page_width_before_solving() {
            let width = i64::from(self.page_width) - i64::from(self.indents[0].spaces);
            if let Some(fixed) = self.pieces.fixed_state(piece, width) {
                self.bind(piece, fixed);
                state = self.bound_state(piece);
                is_unsolved = false;
            }
        }
        if is_unsolved {
            self.unsolved.push(piece);
        }
        self.write_piece(piece, state.unwrap_or(UNSPLIT));
        if is_unsolved {
            self.unsolved.pop();
            self.unsolved_on_line = self.unsolved_on_line.min(self.unsolved.len());
        }
    }

    fn format(&mut self, parent: (PieceId, State), child: PieceId) {
        let shape = std::mem::replace(&mut self.shape, Shape::Inline);
        let mode = std::mem::replace(&mut self.mode, ShapeMode::Merge);
        self.format_inline(child);
        let child_shape = std::mem::replace(&mut self.shape, shape);
        self.mode = mode;
        if !S::EMITS {
            let (piece, state) = parent;
            let allowed = self.pieces.allowed_shapes(piece, state, child);
            let is_invalid = if self.solver.style.is_3_7 {
                child_shape != Shape::Inline && allowed == Shapes::INLINE
            } else {
                !allowed.contains(child_shape)
            };
            if is_invalid && self.pieces.pinned(piece).is_none() {
                self.solution.is_valid = false;
            }
        }
        if child_shape != Shape::Inline {
            self.apply_newline_to_shape(child_shape);
        }
    }

    fn format_all(&mut self, parent: (PieceId, State), children: Slice) {
        for &child in self.pieces.list(children) {
            self.format(parent, child);
        }
    }

    fn format_child(&mut self, parent: (PieceId, State), child: PieceId, separate: bool) {
        if separate {
            self.separate(child);
        } else {
            self.format(parent, child);
        }
    }

    fn write_piece(&mut self, id: PieceId, state: State) {
        let this = (id, state);
        match self.pieces.kind(id) {
            Kind::Space => self.space(),
            Kind::Newline => self.newline(),
            Kind::Code(piece) => {
                if piece.leading_comments.len() > 0 {
                    self.newline();
                    self.format_all(this, piece.leading_comments);
                }
                self.write_text(&piece.text, piece.soft);
                for &comment in &piece.hanging_comments {
                    self.space();
                    self.format(this, comment);
                }
            }
            Kind::Comment(piece) => {
                self.write_text(&piece.text, true);
                self.whitespace(piece.trailing);
                if let Some(toggle) = piece.toggle {
                    self.sink.toggle_formatting(toggle);
                }
            }
            Kind::Adjacent(pieces) => self.format_all(this, *pieces),
            Kind::Assign { left, right, .. } => self.write_assign(this, *left, *right),
            Kind::OldAssign(piece) => self.write_old_assign(this, piece),
            Kind::CaseExpression(piece) => self.write_case_expression(this, piece),
            Kind::Chain(piece) => self.write_chain(this, piece),
            Kind::Clause {
                header,
                clauses,
                allow_leading,
            } => {
                self.format(this, *header);
                self.push_indent(Indent::Expression);
                for (index, &clause) in self.pieces.list(*clauses).iter().enumerate() {
                    self.split_if(if *allow_leading && index == 0 {
                        state == SPLIT
                    } else {
                        state != UNSPLIT
                    });
                    self.format(this, clause);
                }
                self.pop_indent();
            }
            Kind::Constructor(piece) => self.write_constructor(this, piece),
            Kind::ControlFlow { sections, .. } => {
                for (index, section) in sections.iter().enumerate() {
                    self.format(this, section.header);
                    if section.is_block {
                        self.format(this, section.statement);
                    } else {
                        self.push_indent(Indent::Block);
                        self.split_if(state == SPLIT);
                        self.format(this, section.statement);
                        self.pop_indent();
                    }
                    if index + 1 < sections.len() {
                        self.split_if(state == SPLIT && !section.is_block);
                    }
                }
            }
            Kind::For {
                keyword,
                parts,
                indent,
            } => {
                self.format(this, *keyword);
                self.space();
                if *indent {
                    self.push_collapsible_indent();
                }
                self.format(this, *parts);
                if *indent {
                    self.pop_indent();
                }
            }
            Kind::ForIn {
                variable, sequence, ..
            } => {
                self.write_pair(this, *variable, *sequence, state == SPLIT);
            }
            Kind::Grouping(content) => {
                self.push_indent(Indent::Grouping);
                self.mode = ShapeMode::Other;
                self.format(this, *content);
                self.pop_indent();
            }
            Kind::Prefix(content) => {
                self.push_indent(Indent::Grouping);
                self.format(this, *content);
                self.pop_indent();
            }
            Kind::IfCase(piece) => self.write_if_case(this, piece),
            Kind::Infix {
                operands,
                indent,
                conditional,
                is_3_7,
            } => {
                self.push_indent(*indent);
                if *is_3_7 {
                    self.write_operands_3_7(this, *operands);
                } else {
                    self.write_operands(this, *operands, *conditional);
                }
                self.pop_indent();
            }
            Kind::LeadingComment { comments, piece } => {
                self.newline();
                self.format_all(this, *comments);
                self.format(this, *piece);
            }
            Kind::List(piece) => self.write_list(this, piece),
            Kind::ListElement(piece) => self.write_list_element(this, piece),
            Kind::Sequence(elements) => self.write_sequence(*elements),
            Kind::Block {
                left_bracket,
                elements,
                right_bracket,
            } => {
                self.format(this, *left_bracket);
                self.push_indent(Indent::Block);
                self.mode = ShapeMode::Block;
                self.newline();
                self.format(this, *elements);
                self.pop_indent();
                self.newline();
                self.mode = ShapeMode::Merge;
                self.format(this, *right_bracket);
            }
            Kind::SequenceElement(piece) => {
                self.format(this, piece.piece);
                for &comment in self.pieces.list(piece.hanging_comments) {
                    self.space();
                    self.format(this, comment);
                }
            }
            Kind::Type {
                header,
                body,
                body_type,
            } => {
                self.format(this, *header);
                if *body_type != TypeBody::Semicolon {
                    self.space();
                }
                self.format(this, *body);
            }
            Kind::PrimaryType(piece) => self.write_primary_type(this, piece),
            Kind::TypeParameterBound { parameter, bound } => {
                self.write_pair(this, *parameter, *bound, state == BOUND_BEFORE_EXTENDS);
            }
            Kind::TypeTest {
                expression,
                operator,
                ty,
                ..
            } => {
                if state == SPLIT {
                    self.push_indent(Indent::Expression);
                }
                self.format(this, *expression);
                self.split_if(state == SPLIT);
                self.format(this, *operator);
                self.space();
                self.format(this, *ty);
                if state == SPLIT {
                    self.pop_indent();
                }
            }
            Kind::Variable(piece) => self.write_variable(this, piece),
        }
    }

    fn write_pair(
        &mut self,
        this: (PieceId, State),
        first: PieceId,
        second: PieceId,
        splits: bool,
    ) {
        if splits {
            self.push_indent(Indent::Expression);
        }
        self.format(this, first);
        self.split_if(splits);
        self.format(this, second);
        if splits {
            self.pop_indent();
        }
    }

    fn write_assign(&mut self, this: (PieceId, State), left: PieceId, right: PieceId) {
        if this.1 != SPLIT {
            self.format(this, left);
            self.space();
            self.format(this, right);
            return;
        }
        self.push_indent(Indent::Expression);
        self.mode = ShapeMode::BeforeHeadline;
        self.format(this, left);
        self.mode = ShapeMode::AfterHeadline;
        self.newline();
        self.pop_indent();
        self.push_indent(Indent::Assignment);
        self.format(this, right);
        self.pop_indent();
    }

    fn write_old_assign(&mut self, this: (PieceId, State), piece: &OldAssign) {
        let state = this.1;
        if state == OLD_ASSIGN_AT_OPERATOR {
            self.push_indent(Indent::Expression);
        }
        if let Some(left) = piece.left {
            self.format(this, left);
        }
        self.push_indent(Indent::Expression);
        self.format(this, piece.operator);
        self.pop_indent();
        self.split_if(state == OLD_ASSIGN_AT_OPERATOR);
        let indent_right = state == OLD_ASSIGN_BLOCK_LEFT && !piece.can_block_split_right;
        if indent_right {
            self.push_indent(Indent::Expression);
        }
        self.format(this, piece.right);
        if indent_right {
            self.pop_indent();
        }
        if state == OLD_ASSIGN_AT_OPERATOR {
            self.pop_indent();
        }
    }

    fn write_case_expression(&mut self, this: (PieceId, State), piece: &CaseExpression) {
        let state = this.1;
        let indent_pattern = !piece.can_block_split_pattern
            && !piece.pattern_is_logical_or
            && state == CASE_BEFORE_WHEN_AND_BODY;
        if indent_pattern {
            self.push_indent(Indent::Expression);
        }
        self.format(this, piece.pattern);
        if indent_pattern {
            self.pop_indent();
        }
        if let Some(guard) = piece.guard {
            self.push_indent(Indent::Expression);
            self.split_if(state == CASE_BEFORE_WHEN_AND_BODY);
            self.format(this, guard);
            self.pop_indent();
        }
        self.space();
        self.format(this, piece.arrow);
        let indent_body = state != UNSPLIT && state != CASE_BLOCK_BODY;
        if indent_body {
            self.push_indent(Indent::Block);
        }
        self.split_if(state == CASE_BEFORE_BODY || state == CASE_BEFORE_WHEN_AND_BODY);
        self.format(this, piece.body);
        if indent_body {
            self.pop_indent();
        }
    }

    fn write_chain(&mut self, this: (PieceId, State), piece: &Chain) {
        let calls = self.pieces.list(piece.calls);
        let inline_calls = match this.1 {
            SPLIT => 0,
            CHAIN_AFTER_PROPERTIES => piece.leading_properties,
            state => {
                if state == CHAIN_BLOCK_TRAILING_CALL && piece.cascade {
                    self.mode = ShapeMode::Other;
                }
                self.format(this, piece.target);
                self.format_all(this, piece.calls);
                return;
            }
        };
        self.push_indent(piece.indent);
        self.mode = ShapeMode::BeforeHeadline;
        self.format(this, piece.target);
        for &call in &calls[..inline_calls] {
            self.format(this, call);
        }
        self.mode = ShapeMode::AfterHeadline;
        for (index, &call) in calls.iter().enumerate().skip(inline_calls) {
            self.newline();
            self.format_child(this, call, index + 1 < calls.len());
        }
        self.pop_indent();
    }

    fn write_constructor(&mut self, this: (PieceId, State), piece: &Constructor) {
        let state = this.1;
        self.format(this, piece.header);
        if let Some(parameters) = piece.parameters {
            self.format(this, parameters);
        }
        if let Some(redirect) = piece.redirect {
            self.space();
            self.format(this, redirect);
        }
        if let Some(initializers) = piece.initializers {
            self.push_indent(Indent::Block);
            self.split_if(state == CONSTRUCTOR_BEFORE_INITIALIZERS);
            if let Some(separator) = piece.initializer_separator {
                self.format(this, separator);
            }
            self.space();
            self.push_indent(
                if piece.has_optional_parameter && state == CONSTRUCTOR_BETWEEN_INITIALIZERS {
                    Indent::InitializerWithOptionalParameter
                } else {
                    Indent::Initializer
                },
            );
            self.format(this, initializers);
            self.pop_indent();
            self.pop_indent();
        }
        self.format(this, piece.body);
    }

    fn write_if_case(&mut self, this: (PieceId, State), piece: &IfCase) {
        let state = this.1;
        if state != UNSPLIT {
            self.push_indent(Indent::Expression);
        }
        self.format(this, piece.value);
        self.split_if(state == IF_CASE_BEFORE_CASE || state == IF_CASE_BEFORE_BOTH);
        if !piece.can_block_split_pattern {
            self.push_collapsible_indent();
        }
        self.format(this, piece.pattern);
        if !piece.can_block_split_pattern {
            self.pop_indent();
        }
        if let Some(guard) = piece.guard {
            self.split_if(state == IF_CASE_BEFORE_WHEN || state == IF_CASE_BEFORE_BOTH);
            self.format(this, guard);
        }
        if state != UNSPLIT {
            self.pop_indent();
        }
    }

    fn write_operands_3_7(&mut self, this: (PieceId, State), operands: Slice) {
        let splits = this.1 == SPLIT;
        let count = operands.len();
        for (index, &operand) in self.pieces.list(operands).iter().enumerate() {
            let is_last = index + 1 == count;
            self.format_child(this, operand, splits && index > 0 && !is_last);
            if !is_last {
                self.split_if(splits);
            }
        }
    }

    fn write_operands(&mut self, this: (PieceId, State), operands: Slice, conditional: bool) {
        let splits = this.1 == SPLIT;
        let count = operands.len();
        for (index, &operand) in self.pieces.list(operands).iter().enumerate() {
            if index == 0 {
                if conditional {
                    self.mode = ShapeMode::BeforeHeadline;
                }
                self.format(this, operand);
                if conditional {
                    self.mode = ShapeMode::AfterHeadline;
                }
                continue;
            }
            self.split_if(splits);
            if conditional {
                self.push_indent(Indent::Block);
            }
            self.format_child(this, operand, splits && index + 1 < count);
            if conditional {
                self.pop_indent();
            }
        }
    }

    fn write_list(&mut self, this: (PieceId, State), piece: &List) {
        let state = this.1;
        let splits = state == SPLIT;
        let elements = self.pieces.list(piece.elements);
        let spaced = piece.style.space_when_unsplit && !elements.is_empty();
        if let Some(before) = piece.before {
            self.format(this, before);
            if state != UNSPLIT {
                self.push_indent(Indent::Block);
            }
            if piece.block_shaped {
                self.mode = ShapeMode::Block;
            }
            if splits || spaced {
                self.split_if(splits);
            }
        }
        for (index, &id) in elements.iter().enumerate() {
            let Kind::ListElement(element) = self.pieces.kind(id) else {
                continue;
            };
            let indents = state == UNSPLIT && element.indent_when_block_formatted;
            if indents {
                self.push_indent(Indent::Expression);
            }
            let is_last = index + 1 == elements.len();
            let separate = splits
                && (index > 0 || piece.before.is_some())
                && (!is_last || piece.after.is_some());
            self.format_child(this, id, separate);
            if indents {
                self.pop_indent();
            }
            if is_last {
                continue;
            }
            if splits && element.blank_after {
                self.whitespace(Whitespace::BlankLine);
            } else if splits || element.delimiter.is_empty() {
                self.split_if(splits);
            }
        }
        if let Some(after) = piece.after {
            if splits {
                self.pop_indent();
            }
            if splits || spaced {
                self.split_if(splits);
            }
            if piece.block_shaped {
                self.mode = ShapeMode::Merge;
            }
            self.format(this, after);
        }
    }

    fn write_list_element(&mut self, this: (PieceId, State), piece: &ListElement) {
        for &comment in self.pieces.list(piece.leading_comments) {
            self.format(this, comment);
            self.space();
        }
        let hanging = self.pieces.list(piece.hanging_comments);
        let (inline, hanging) = hanging.split_at(piece.comments_before_delimiter);
        if let Some(content) = piece.content {
            self.format(this, content);
            for &comment in inline {
                self.space();
                self.format(this, comment);
            }
            if this.1 == LIST_ELEMENT_COMMA {
                self.write(",", 1, true);
            }
            if !piece.delimiter.is_empty() {
                self.space();
                self.write(piece.delimiter, piece.delimiter.len() as u32, false);
            }
        }
        for (index, &comment) in hanging.iter().enumerate() {
            if index > 0 || !inline.is_empty() || piece.content.is_some() {
                self.space();
            }
            self.format(this, comment);
        }
    }

    fn write_sequence(&mut self, elements: Slice) {
        self.push_indent(Indent::None);
        let elements = self.pieces.list(elements);
        for (index, &element) in elements.iter().enumerate() {
            self.separate(element);
            let Some(&next) = elements.get(index + 1) else {
                break;
            };
            if let (Kind::SequenceElement(element), Kind::SequenceElement(next)) =
                (self.pieces.kind(element), self.pieces.kind(next))
            {
                self.pop_indent();
                self.push_indent(next.indent);
                self.whitespace(if element.blank_after {
                    Whitespace::BlankLine
                } else {
                    Whitespace::Newline
                });
            }
        }
        self.pop_indent();
    }

    fn write_primary_type(&mut self, this: (PieceId, State), piece: &PrimaryType) {
        let state = this.1;
        self.format(this, piece.header);
        self.format(this, piece.parameters);
        let clauses = self.pieces.list(piece.clauses);
        let splits_first = state == TYPE_BEFORE_CLAUSES || state == SPLIT;
        let splits_rest = splits_first || state == TYPE_BETWEEN_CLAUSES;
        let indent = splits_first || splits_rest && clauses.len() > 1;
        if indent {
            self.push_indent(Indent::Infix);
        }
        for (index, &clause) in clauses.iter().enumerate() {
            self.split_if(if index == 0 {
                splits_first
            } else {
                splits_rest
            });
            self.format(this, clause);
        }
        if indent {
            self.pop_indent();
        }
        if piece.body_type != TypeBody::Semicolon {
            self.space();
        }
        self.format(this, piece.body);
    }

    fn write_variable(&mut self, this: (PieceId, State), piece: &Variable) {
        let state = this.1;
        self.format(this, piece.header);
        if state == VARIABLE_BETWEEN {
            self.push_indent(Indent::Expression);
        }
        self.split_if(state == VARIABLE_AFTER_TYPE);
        for (index, &variable) in self.pieces.list(piece.variables).iter().enumerate() {
            if index > 0 {
                self.split_if(state != UNSPLIT);
            }
            self.format(this, variable);
        }
        if state == VARIABLE_BETWEEN {
            self.pop_indent();
        }
    }
}
