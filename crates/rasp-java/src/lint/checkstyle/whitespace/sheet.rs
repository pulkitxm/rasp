use crate::arena::Arena;
use crate::ast::{ClassKind, Data, Id, UnaryOp};
use crate::lint::{File, Finding};
use crate::token::{Token, TokenKind};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(crate) struct Marks(u32);

impl Marks {
    pub(crate) const BINARY: Self = Self(1);
    pub(crate) const POSTFIX: Self = Self(1 << 1);
    pub(crate) const TERNARY: Self = Self(1 << 2);
    pub(crate) const SPACED_COLON: Self = Self(1 << 3);
    pub(crate) const CASE_END: Self = Self(1 << 4);
    pub(crate) const LABEL_COLON: Self = Self(1 << 5);
    pub(crate) const CAST: Self = Self(1 << 6);
    pub(crate) const ANNOTATION_END: Self = Self(1 << 8);
    pub(crate) const ANNOTATION_ARGUMENTS: Self = Self(1 << 9);
    pub(crate) const YIELD: Self = Self(1 << 10);
    pub(crate) const WHEN: Self = Self(1 << 11);
    pub(crate) const ARRAY_BRACE: Self = Self(1 << 12);
    pub(crate) const EMPTY_HEADER_PART: Self = Self(1 << 13);
    pub(crate) const BLOCK: Self = Self(1 << 31);
    pub(crate) const BODY: Self = Self(1 << 14);
    pub(crate) const CASE_BLOCK: Self = Self(1 << 15);
    pub(crate) const EXPLICIT_ARGUMENTS: Self = Self(1 << 16);
    pub(crate) const ANNOTATION_ELEMENT: Self = Self(1 << 17);
    pub(crate) const EMPTY_STATEMENT: Self = Self(1 << 18);
    pub(crate) const FOR_INIT_END: Self = Self(1 << 20);
    pub(crate) const FIRST_OF_ANNOTATIONS: Self = Self(1 << 19);
    pub(crate) const TIGHT_ARGUMENTS: Self = Self(1 << 21);
    pub(crate) const TYPE_PARAMETERS: Self = Self(1 << 23);
    pub(crate) const LATER_FIELD_END: Self = Self(1 << 24);
    pub(crate) const INDEX: Self = Self(1 << 25);
    pub(crate) const EXACT_BLOCK: Self = Self(1 << 26);
    pub(crate) const ANNOTATED_ELLIPSIS: Self = Self(1 << 27);
    pub(crate) const FREE_BEFORE: Self = Self(1 << 28);
    pub(crate) const FREE_AFTER: Self = Self(1 << 29);
    pub(crate) const FAR_COLON: Self = Self(1 << 30);
    pub(crate) const NESTED_SWITCH: Self = Self(1 << 22);

    pub(crate) const fn has(self, other: Self) -> bool {
        self.0 & other.0 != 0
    }
}

pub(crate) struct Sheet<'f, 's> {
    pub file: &'f File<'s>,
    pub marks: Vec<Marks>,
    pub partners: Arena<usize>,
}

const fn is_space(byte: u8) -> bool {
    matches!(byte, b' ' | b'\t' | 0x0b | 0x0c)
}

const fn is_line_end(byte: u8) -> bool {
    matches!(byte, b'\n' | b'\r')
}

fn partners(tokens: &[Token]) -> Arena<usize> {
    let mut partners: Arena<usize> = (0..tokens.len()).collect();
    let mut open = Vec::new();
    for (index, token) in tokens.iter().enumerate() {
        match token.kind {
            TokenKind::LeftParen | TokenKind::LeftBrace | TokenKind::LeftBracket => {
                open.push(index);
            }
            TokenKind::RightParen | TokenKind::RightBrace | TokenKind::RightBracket => {
                if let Some(first) = open.pop() {
                    partners[first] = index;
                    partners[index] = first;
                }
            }
            _ => {}
        }
    }
    partners
}

impl<'f, 's> Sheet<'f, 's> {
    pub(crate) fn new(file: &'f File<'s>) -> Self {
        let tokens = &file.lexed.tokens;
        let mut sheet = Self {
            file,
            marks: vec![Marks::default(); tokens.len()],
            partners: partners(tokens),
        };
        for (id, _) in file.nodes() {
            sheet.mark_node(id);
        }
        sheet
    }

    fn mark(&mut self, index: usize, mark: Marks) {
        if let Some(marks) = self.marks.get_mut(index) {
            marks.0 |= mark.0;
        }
    }

    fn mark_pair(&mut self, index: usize, mark: Marks) {
        self.mark(index, mark);
        self.mark(self.partner(index), mark);
    }

    fn mark_explicit_arguments(&mut self, arguments: &[Id]) {
        if let Some(last) = arguments.last() {
            let end = self.file.ast[*last].end;
            let after = self.file.token_index(end);
            let shared = after
                .checked_sub(1)
                .filter(|before| self.token(*before).is_some_and(|token| token.end > end));
            self.mark(shared.unwrap_or(after), Marks::EXPLICIT_ARGUMENTS);
        }
    }

    fn mark_annotations(&mut self, annotations: &[Id]) {
        if let Some(first) = annotations.first() {
            let after = self.file.token_index(self.file.ast[*first].end);
            self.mark(after.saturating_sub(1), Marks::FIRST_OF_ANNOTATIONS);
        }
    }

    fn mark_modifier_annotations(&mut self, id: Id, annotations: &[Id]) {
        let mut holders = self.file.ancestors(id).map(|id| self.file.data(id));
        match holders.next() {
            Some(Data::Variable(variable)) => {
                let component = matches!(
                    holders.next(),
                    Some(Data::Class(class)) if class.record_components.last().is_some_and(|last| {
                        self.file.ast[id].start <= self.file.ast[*last].start
                    })
                );
                if variable.enum_constant || component {
                    self.mark_annotations(annotations);
                }
            }
            Some(Data::Method(method)) => {
                if let Some(parameter) = method.type_params.first() {
                    let start = self.file.ast[*parameter].start;
                    let late = annotations
                        .iter()
                        .position(|annotation| self.file.ast[*annotation].start > start);
                    let after = late.and_then(|late| annotations.get(late..));
                    self.mark_annotations(after.unwrap_or_default());
                }
            }
            _ => {}
        }
    }

    fn mark_tight_arguments(&mut self, id: Id, plain_only: bool) {
        let mut id = id;
        loop {
            match self.file.data(id) {
                Data::ArrayType { element: ty } | Data::AnnotatedType { ty, .. } => id = *ty,
                Data::ParameterizedType { ty, .. } => {
                    let plain = matches!(self.file.data(*ty), Data::Identifier { .. });
                    if plain || !plain_only {
                        let after = self.file.token_index(self.file.ast[id].end);
                        self.mark(after.saturating_sub(1), Marks::TIGHT_ARGUMENTS);
                    }
                    return;
                }
                _ => return,
            }
        }
    }

    fn starts_expression(&self, id: Id) -> bool {
        self.file
            .ancestors(id)
            .map(|id| self.file.data(id))
            .find(|data| !matches!(data, Data::Parenthesized { .. }))
            .is_some_and(|data| match data {
                Data::ArrayAccess { index, .. } => *index == id,
                Data::MethodInvocation { select, .. } => *select != id,
                Data::Assignment { .. }
                | Data::CompoundAssignment { .. }
                | Data::Binary { .. }
                | Data::Unary { .. }
                | Data::Conditional { .. }
                | Data::TypeCast { .. }
                | Data::InstanceOf { .. }
                | Data::MemberSelect { .. }
                | Data::MemberReference { .. } => false,
                _ => true,
            })
    }

    fn mark_annotation_element(&mut self, from: u32, name: &str) {
        let mut index = self.file.token_index(from);
        while let Some(token) = self.token(index) {
            if token.kind == TokenKind::Identifier
                && self.kind(index + 1) == TokenKind::LeftParen
                && !matches!(self.previous_kind(index), TokenKind::At | TokenKind::Dot)
                && self.file.token_text(token) == name
            {
                self.mark(index + 1, Marks::ANNOTATION_ELEMENT);
                return;
            }
            index += 1;
        }
    }

    fn block_marks(&self, id: Id, is_static: bool) -> [Marks; 2] {
        let none = Marks::default();
        match self.file.parent(id).map(|parent| self.file.data(parent)) {
            Some(
                Data::Method(_)
                | Data::While { .. }
                | Data::DoWhile { .. }
                | Data::For { .. }
                | Data::ForEach { .. }
                | Data::Lambda { .. },
            ) => [Marks::BODY, none],
            Some(
                Data::If { .. } | Data::Try { .. } | Data::Catch { .. } | Data::Synchronized { .. },
            ) => [Marks::BODY, Marks::EXACT_BLOCK],
            Some(Data::Class(_)) if is_static => [Marks::BODY, Marks::EXACT_BLOCK],
            Some(Data::Case { rule: true, .. }) => [none, none],
            Some(Data::Case { statements, .. }) if statements.first() == Some(&id) => [none, none],
            _ => [none, Marks::EXACT_BLOCK],
        }
    }

    fn mark_initializers(&mut self, members: &[Id], close: usize) {
        let open = self.partner(close);
        for member in members {
            if !matches!(
                self.file.data(*member),
                Data::Block {
                    is_static: false,
                    ..
                }
            ) {
                continue;
            }
            let node = &self.file.ast[*member];
            let first = self.file.token_index(node.start);
            let last = self.file.token_index(node.end).saturating_sub(1);
            self.mark(first, Marks::FREE_BEFORE);
            if first == open + 1 {
                self.mark(open, Marks::FREE_AFTER);
            }
            if last + 1 == close {
                self.mark(last, Marks::FREE_AFTER);
                self.mark(close, Marks::FREE_BEFORE);
            }
        }
    }

    fn mark_case_colon(&mut self, colon: usize, label: Id) {
        let file = self.file;
        let node = &file.ast[label];
        let last = || file.token_index(node.end).saturating_sub(1);
        let first = file.token_index(node.start);
        let anchor = match &node.data {
            Data::ConstantCaseLabel { expr } => self.operator_of(*expr),
            Data::PatternCaseLabel { pattern } => self.pattern_anchor(*pattern).unwrap_or(first),
            Data::DefaultCaseLabel => first,
            _ => last(),
        };
        if self.breaks_from(anchor, colon) {
            self.mark(colon, Marks::FAR_COLON);
        }
    }

    pub(crate) fn pattern_anchor(&self, pattern: Id) -> Option<usize> {
        let ty = match self.file.data(pattern) {
            Data::BindingPattern { variable } => match self.file.data(*variable) {
                Data::Variable(variable)
                    if self.file.ast[variable.modifiers].end
                        == self.file.ast[variable.modifiers].start =>
                {
                    variable.ty?
                }
                _ => return None,
            },
            Data::DeconstructionPattern { deconstructor, .. } => *deconstructor,
            _ => return None,
        };
        Some(self.operator_of(ty))
    }

    pub(crate) fn is_constructor(&self, select: Id) -> bool {
        match self.file.data(select) {
            Data::Identifier { name } | Data::MemberSelect { name, .. } => {
                matches!(*name, "this" | "super")
            }
            _ => false,
        }
    }

    pub(crate) fn operator_of(&self, id: Id) -> usize {
        let file = self.file;
        let node = &file.ast[id];
        let last = file.token_index(node.end).saturating_sub(1);
        let after = |id: Id| file.token_index(file.ast[id].end);
        match &node.data {
            Data::Binary { left, .. } => after(*left),
            Data::Assignment { target, .. } | Data::CompoundAssignment { target, .. } => {
                after(*target)
            }
            Data::InstanceOf { expr, .. } | Data::MemberReference { expr, .. } => after(*expr),
            Data::Conditional { condition, .. } => after(*condition),
            Data::MethodInvocation { .. } | Data::ArrayAccess { .. } => self.partner(last),
            Data::MemberSelect { .. } => last.saturating_sub(1),
            Data::NewClass {
                enclosing: Some(enclosing),
                ..
            } => after(*enclosing),
            Data::Lambda { params, .. }
                if self.kind(file.token_index(node.start)) != TokenKind::LeftParen =>
            {
                params.last().map_or(last, |param| after(*param))
            }
            Data::Lambda { .. } => self.partner(file.token_index(node.start)) + 1,
            _ => file.token_index(node.start),
        }
    }

    pub(crate) fn partner(&self, index: usize) -> usize {
        self.partners.find(index).copied().unwrap_or(index)
    }

    fn mark_only_case_block(&mut self, id: Id, statements: &[Id]) {
        if let [only] = statements
            && *only == id
        {
            let open = self.file.token_index(self.file.ast[id].start);
            if !self.has_comment_after(open.saturating_sub(1)) {
                self.mark(open, Marks::CASE_BLOCK);
            }
        }
    }

    fn mark_ellipsis(&mut self, ty: Id, ellipsis: usize) {
        if self.kind(ellipsis) != TokenKind::Ellipsis {
            return;
        }
        let mut id = ty;
        loop {
            match self.file.data(id) {
                Data::ArrayType { element } => id = *element,
                Data::AnnotatedType { annotations, ty }
                    if matches!(self.file.data(*ty), Data::ArrayType { .. }) =>
                {
                    let has_arguments = annotations.iter().any(|annotation| {
                        let last = self.file.token_index(self.file.ast[*annotation].end);
                        self.previous_kind(last) == TokenKind::RightParen
                    });
                    if has_arguments {
                        self.mark(ellipsis, Marks::ANNOTATED_ELLIPSIS);
                        return;
                    }
                    id = *ty;
                }
                _ => return,
            }
        }
    }

    #[expect(
        clippy::too_many_lines,
        reason = "one flat table of cases reads best in one place"
    )]
    fn mark_node(&mut self, id: Id) {
        let file = self.file;
        let node = &file.ast[id];
        let (start, end, data) = (node.start, node.end, &node.data);
        let parent = file.parent(id).map(|parent| file.data(parent));
        let end_of = |id| file.ast[id].end;
        let first = || file.token_index(start);
        let last = || file.token_index(end).saturating_sub(1);
        match data {
            Data::Binary { left, .. } => {
                self.mark(file.token_index(end_of(*left)), Marks::BINARY);
            }
            Data::Unary {
                op: UnaryOp::PostIncrement | UnaryOp::PostDecrement,
                ..
            } => self.mark(last(), Marks::POSTFIX),
            Data::Conditional {
                condition, then, ..
            } => {
                self.mark(file.token_index(end_of(*condition)), Marks::TERNARY);
                self.mark(file.token_index(end_of(*then)), Marks::SPACED_COLON);
            }
            Data::ForEach { variable, .. } => {
                self.mark(file.token_index(end_of(*variable)), Marks::SPACED_COLON);
            }
            Data::Assert {
                condition,
                detail: Some(_),
            } => self.mark(file.token_index(end_of(*condition)), Marks::SPACED_COLON),
            Data::Case { labels, guard, .. } => {
                if let Some(label) = labels.last() {
                    let after = file.token_index(end_of(*label));
                    if let Some(guard) = guard {
                        self.mark(after, Marks::WHEN);
                        let end = file.token_index(end_of(*guard));
                        self.mark(end, Marks::CASE_END);
                        if self.breaks_from(after, end) {
                            self.mark(end, Marks::FAR_COLON);
                        }
                    } else {
                        self.mark(after, Marks::CASE_END);
                        self.mark_case_colon(after, *label);
                    }
                }
            }
            Data::Labeled { .. } => self.mark(first() + 1, Marks::LABEL_COLON),
            Data::TypeCast { .. } => self.mark_pair(first(), Marks::CAST),
            Data::Annotation { ty, .. } => {
                self.mark(last(), Marks::ANNOTATION_END);
                self.mark(file.token_index(end_of(*ty)), Marks::ANNOTATION_ARGUMENTS);
            }
            Data::Modifiers { annotations, .. } => self.mark_modifier_annotations(id, annotations),
            Data::Package { annotations, .. }
            | Data::Module { annotations, .. }
            | Data::TypeParameter { annotations, .. }
            | Data::AnnotatedType { annotations, .. } => self.mark_annotations(annotations),
            Data::Variable(variable) => {
                if let Some(ty) = variable.ty {
                    self.mark_ellipsis(ty, last().saturating_sub(1));
                }
            }
            Data::ArrayAccess { index, .. } => {
                let open = file.token_index(file.ast[*index].start).saturating_sub(1);
                self.mark(open, Marks::INDEX);
            }
            Data::Yield { .. } => self.mark(first(), Marks::YIELD),
            Data::NewArray {
                ty,
                annotations,
                dim_annotations,
                initializers,
                ..
            } => {
                self.mark_annotations(annotations);
                for annotations in dim_annotations {
                    self.mark_annotations(annotations);
                }
                if let Some(ty) = ty {
                    self.mark_tight_arguments(*ty, false);
                }
                if initializers.is_some() {
                    self.mark_pair(last(), Marks::ARRAY_BRACE);
                }
            }
            Data::Block { is_static, .. } => {
                self.mark_pair(last(), Marks::BLOCK);
                for mark in self.block_marks(id, *is_static) {
                    self.mark_pair(last(), mark);
                }
                if matches!(parent, Some(Data::Method(method)) if method.constructor || method.compact)
                {
                    let open = self.partner(last());
                    if self.is_empty_body(open) {
                        self.mark(open, Marks::EXACT_BLOCK);
                        self.mark(open, Marks::FREE_AFTER);
                    }
                }
                if let Some(Data::Case { statements, .. }) = parent {
                    self.mark_only_case_block(id, statements);
                }
            }
            Data::Switch { .. } => self.mark_pair(last(), Marks::BODY),
            Data::SwitchExpression { .. } => {
                self.mark_pair(last(), Marks::BODY);
                if self.starts_expression(id) {
                    self.mark(first(), Marks::NESTED_SWITCH);
                }
            }
            Data::Class(class) if class.kind != ClassKind::Implicit => {
                let holder = file.ancestors(id).nth(1).map(|holder| file.data(holder));
                let constant =
                    matches!(holder, Some(Data::Variable(variable)) if variable.enum_constant);
                if !constant {
                    self.mark_pair(last(), Marks::BODY);
                }
                self.mark_initializers(&class.members, last());
                for pair in class.members.windows(2) {
                    if let [before, after] = pair
                        && let Data::Variable(field) = file.data(*after)
                        && field.init.is_none()
                        && file.ast[*before].start == file.ast[*after].start
                    {
                        let end = file.token_index(end_of(*after)).saturating_sub(1);
                        if self.kind(end) == TokenKind::Semicolon {
                            self.mark(end.saturating_sub(1), Marks::LATER_FIELD_END);
                        }
                    }
                }
            }
            Data::Method(method) => {
                if let Some(first) = method.type_params.first() {
                    let open = file.token_index(file.ast[*first].start).saturating_sub(1);
                    self.mark(open, Marks::TYPE_PARAMETERS);
                }
                if let Some(Data::Class(class)) = parent
                    && class.kind == ClassKind::Annotation
                {
                    self.mark_annotation_element(file.ast[method.modifiers].end, method.name);
                }
            }
            Data::EmptyStatement if !matches!(parent, Some(Data::CompilationUnit { .. })) => {
                self.mark(first(), Marks::EMPTY_STATEMENT);
            }
            Data::MethodInvocation { type_args, .. } | Data::NewClass { type_args, .. } => {
                self.mark_explicit_arguments(type_args);
            }
            Data::MemberReference {
                expr, type_args, ..
            } => {
                self.mark_explicit_arguments(type_args);
                self.mark_tight_arguments(*expr, true);
            }
            Data::For { init, update, .. } => {
                let open = first() + 1;
                let init_end = init
                    .last()
                    .map_or(open + 1, |last| file.token_index(end_of(*last)));
                self.mark(init_end, Marks::FOR_INIT_END);
                if init.is_empty() {
                    self.mark(open, Marks::EMPTY_HEADER_PART);
                }
                if update.is_empty()
                    && let Some(close) = self.partners.find(open)
                {
                    self.mark(*close, Marks::EMPTY_HEADER_PART);
                }
            }
            Data::Try { resources, .. } if !resources.is_empty() => {
                if let Some(close) = self.partners.find(first() + 1).copied()
                    && self
                        .token(close.wrapping_sub(1))
                        .is_some_and(|token| token.kind == TokenKind::Semicolon)
                {
                    self.mark(close, Marks::EMPTY_HEADER_PART);
                }
            }
            _ => {}
        }
    }

    pub(crate) fn token(&self, index: usize) -> Option<Token> {
        self.file.lexed.tokens.get(index).copied()
    }

    pub(crate) fn kind(&self, index: usize) -> TokenKind {
        self.token(index).map_or(TokenKind::Eof, |token| token.kind)
    }

    pub(crate) fn previous_kind(&self, index: usize) -> TokenKind {
        index
            .checked_sub(1)
            .map_or(TokenKind::Eof, |index| self.kind(index))
    }

    pub(crate) fn tokens(&self) -> impl Iterator<Item = (usize, Token, Marks)> {
        self.file
            .lexed
            .tokens
            .iter()
            .zip(&self.marks)
            .enumerate()
            .map(|(index, (token, marks))| (index, *token, *marks))
    }

    pub(crate) fn has(&self, index: usize, mark: Marks) -> bool {
        self.marks.get(index).is_some_and(|marks| marks.has(mark))
    }

    pub(crate) fn is_empty_body(&self, open: usize) -> bool {
        self.kind(open) == TokenKind::LeftBrace && self.kind(open + 1) == TokenKind::RightBrace
    }

    fn byte_before(&self, at: u32) -> Option<u8> {
        let before = (at as usize).checked_sub(1)?;
        let byte = self.file.source.as_bytes().get(before).copied()?;
        (!is_line_end(byte)).then_some(byte)
    }

    fn byte_at(&self, at: u32) -> Option<u8> {
        let byte = self.file.source.as_bytes().get(at as usize).copied()?;
        (!is_line_end(byte)).then_some(byte)
    }

    pub(crate) fn has_wide_gap_before(&self, at: u32) -> bool {
        let source = self.file.source.as_bytes();
        let before = source.get(..at as usize).unwrap_or_default();
        let width = before
            .iter()
            .rev()
            .take_while(|byte| is_space(**byte))
            .count();
        let gap = before.len() - width;
        match before.get(..gap).and_then(<[u8]>::last) {
            None => false,
            Some(byte) if is_line_end(*byte) => false,
            _ => {
                let line = self.file.line_start(self.file.line_index(at));
                let is_wide = width > 1 || before.last() != Some(&b' ') && at as usize > line + 2;
                width > 0 && is_wide && !self.ends_comment(gap)
            }
        }
    }

    fn ends_comment(&self, at: usize) -> bool {
        self.file
            .lexed
            .comments
            .binary_search_by(|comment| (comment.end as usize).cmp(&at))
            .is_ok()
    }

    pub(crate) fn space_before(&self, at: u32) -> bool {
        self.byte_before(at).is_some_and(is_space)
    }

    pub(crate) fn touches_before(&self, at: u32) -> bool {
        self.byte_before(at).is_some_and(|byte| !is_space(byte))
    }

    pub(crate) fn space_after(&self, end: u32) -> bool {
        self.byte_at(end).is_some_and(is_space)
    }

    pub(crate) fn touches_after(&self, end: u32) -> bool {
        self.byte_at(end).is_some_and(|byte| !is_space(byte))
    }

    fn breaks_from(&self, first: usize, second: usize) -> bool {
        match (self.token(first), self.token(second)) {
            (Some(first), Some(second)) => {
                let text = self.file.source.as_bytes();
                let text = text.get(first.start as usize..second.start as usize);
                text.unwrap_or_default().iter().copied().any(is_line_end)
            }
            _ => false,
        }
    }

    fn between(&self, first: usize, second: usize) -> &[u8] {
        match (self.token(first), self.token(second)) {
            (Some(first), Some(second)) => {
                let gap = first.end as usize..second.start as usize;
                self.file.source.as_bytes().get(gap).unwrap_or_default()
            }
            _ => &[],
        }
    }

    pub(crate) fn breaks_between(&self, first: usize, second: usize) -> bool {
        self.between(first, second).iter().copied().any(is_line_end)
    }

    pub(crate) fn has_comment_after(&self, index: usize) -> bool {
        self.between(index, index + 1).contains(&b'/')
    }

    pub(crate) fn is_last_on_line(&self, end: u32) -> bool {
        let rest = self.file.source.as_bytes().get(end as usize..);
        rest.unwrap_or_default()
            .iter()
            .find(|byte| !is_space(**byte))
            .is_none_or(|byte| is_line_end(*byte))
    }

    pub(crate) fn follows_comment(&self, at: u32) -> bool {
        self.byte_before(at) == Some(b'/')
    }

    pub(crate) fn touches_any(&self, end: u32, bytes: &[u8]) -> bool {
        self.byte_at(end).is_some_and(|byte| bytes.contains(&byte))
    }

    pub(crate) fn report(
        &self,
        found: &mut Vec<Finding>,
        rule: &'static str,
        at: u32,
        message: &str,
    ) {
        found.push(self.file.token_finding(rule, at, message.to_owned()));
    }
}
