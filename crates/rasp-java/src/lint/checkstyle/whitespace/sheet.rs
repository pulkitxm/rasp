use crate::ast::{ClassKind, Data, Id, UnaryOp};
use crate::lint::{File, Finding};
use crate::token::{Token, TokenKind};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(super) struct Marks(u32);

impl Marks {
    pub const BINARY: Self = Self(1);
    pub const POSTFIX: Self = Self(1 << 1);
    pub const TERNARY: Self = Self(1 << 2);
    pub const SPACED_COLON: Self = Self(1 << 3);
    pub const CASE_END: Self = Self(1 << 4);
    pub const LABEL_COLON: Self = Self(1 << 5);
    pub const CAST: Self = Self(1 << 6);
    pub const ANNOTATION_START: Self = Self(1 << 7);
    pub const ANNOTATION_END: Self = Self(1 << 8);
    pub const ANNOTATION_ARGUMENTS: Self = Self(1 << 9);
    pub const YIELD: Self = Self(1 << 10);
    pub const WHEN: Self = Self(1 << 11);
    pub const ARRAY_BRACE: Self = Self(1 << 12);
    pub const EMPTY_HEADER_PART: Self = Self(1 << 13);
    pub const BODY: Self = Self(1 << 14);
    pub const CASE_BLOCK: Self = Self(1 << 15);
    pub const EXPLICIT_ARGUMENTS: Self = Self(1 << 16);
    pub const ANNOTATION_ELEMENT: Self = Self(1 << 17);
    pub const EMPTY_STATEMENT: Self = Self(1 << 18);
    pub const FOR_INIT_END: Self = Self(1 << 20);
    pub const FIRST_OF_ANNOTATIONS: Self = Self(1 << 19);
    pub const TIGHT_ARGUMENTS: Self = Self(1 << 21);
    pub const TYPE_PARAMETERS: Self = Self(1 << 23);
    pub const LATER_FIELD_END: Self = Self(1 << 24);
    pub const NESTED_SWITCH: Self = Self(1 << 22);

    pub const fn has(self, other: Self) -> bool {
        self.0 & other.0 != 0
    }
}

pub(super) struct Sheet<'f, 's> {
    pub file: &'f File<'s>,
    pub marks: Vec<Marks>,
    pub partners: Vec<usize>,
}

const fn is_space(byte: u8) -> bool {
    matches!(byte, b' ' | b'\t' | 0x0b | 0x0c)
}

const fn is_line_end(byte: u8) -> bool {
    matches!(byte, b'\n' | b'\r')
}

fn partners(tokens: &[Token]) -> Vec<usize> {
    let mut partners: Vec<usize> = (0..tokens.len()).collect();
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
    pub fn new(file: &'f File<'s>) -> Self {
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
        let partner = self.partners.get(index).copied().unwrap_or(index);
        self.mark(partner, mark);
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
                    Some(Data::Class(class)) if class.record_components.iter().any(|component| {
                        self.file.parent(id) == Some(*component)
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
                    self.mark_annotations(late.map_or(&[], |late| &annotations[late..]));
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

    fn block_mark(&self, id: Id, is_static: bool) -> Marks {
        match self.file.parent(id).map(|parent| self.file.data(parent)) {
            Some(
                Data::Method(_)
                | Data::While { .. }
                | Data::DoWhile { .. }
                | Data::For { .. }
                | Data::ForEach { .. }
                | Data::If { .. }
                | Data::Try { .. }
                | Data::Catch { .. }
                | Data::Synchronized { .. }
                | Data::Lambda { .. },
            ) => Marks::BODY,
            Some(Data::Class(_)) if is_static => Marks::BODY,
            Some(Data::Case { statements, .. }) if statements.first() == Some(&id) => {
                Marks::CASE_BLOCK
            }
            _ => Marks::default(),
        }
    }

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
                    let label = file.token_index(end_of(*label));
                    if let Some(guard) = guard {
                        self.mark(label, Marks::WHEN);
                        self.mark(file.token_index(end_of(*guard)), Marks::CASE_END);
                    } else {
                        self.mark(label, Marks::CASE_END);
                    }
                }
            }
            Data::Labeled { .. } => self.mark(first() + 1, Marks::LABEL_COLON),
            Data::TypeCast { .. } => self.mark_pair(first(), Marks::CAST),
            Data::Annotation { ty, .. } => {
                self.mark(first(), Marks::ANNOTATION_START);
                self.mark(last(), Marks::ANNOTATION_END);
                self.mark(file.token_index(end_of(*ty)), Marks::ANNOTATION_ARGUMENTS);
            }
            Data::Modifiers { annotations, .. } => self.mark_modifier_annotations(id, annotations),
            Data::Package { annotations, .. }
            | Data::Module { annotations, .. }
            | Data::TypeParameter { annotations, .. }
            | Data::AnnotatedType { annotations, .. } => self.mark_annotations(annotations),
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
                self.mark_pair(last(), self.block_mark(id, *is_static));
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
                for pair in class.members.windows(2) {
                    if let [before, after] = pair
                        && let Data::Variable(field) = file.data(*after)
                        && field.init.is_none()
                        && file.ast[*before].start == file.ast[*after].start
                    {
                        let end = file.token_index(end_of(*after));
                        self.mark(end.saturating_sub(2), Marks::LATER_FIELD_END);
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
                self.mark(first(), Marks::EMPTY_STATEMENT)
            }
            Data::MethodInvocation { type_args, .. } | Data::NewClass { type_args, .. } => {
                self.mark_explicit_arguments(type_args)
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
                    && let Some(close) = self.partners.get(open)
                {
                    self.mark(*close, Marks::EMPTY_HEADER_PART);
                }
            }
            Data::Try { resources, .. } if !resources.is_empty() => {
                if let Some(close) = self.partners.get(first() + 1).copied()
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

    pub fn token(&self, index: usize) -> Option<Token> {
        self.file.lexed.tokens.get(index).copied()
    }

    pub fn kind(&self, index: usize) -> TokenKind {
        self.token(index).map_or(TokenKind::Eof, |token| token.kind)
    }

    pub fn previous_kind(&self, index: usize) -> TokenKind {
        index
            .checked_sub(1)
            .map_or(TokenKind::Eof, |index| self.kind(index))
    }

    pub fn tokens(&self) -> impl Iterator<Item = (usize, Token, Marks)> {
        self.file
            .lexed
            .tokens
            .iter()
            .zip(&self.marks)
            .enumerate()
            .map(|(index, (token, marks))| (index, *token, *marks))
    }

    pub fn has(&self, index: usize, mark: Marks) -> bool {
        self.marks.get(index).is_some_and(|marks| marks.has(mark))
    }

    pub fn is_empty_body(&self, open: usize) -> bool {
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

    pub fn space_before(&self, at: u32) -> bool {
        self.byte_before(at).is_some_and(is_space)
    }

    pub fn touches_before(&self, at: u32) -> bool {
        self.byte_before(at).is_some_and(|byte| !is_space(byte))
    }

    pub fn space_after(&self, end: u32) -> bool {
        self.byte_at(end).is_some_and(is_space)
    }

    pub fn touches_after(&self, end: u32) -> bool {
        self.byte_at(end).is_some_and(|byte| !is_space(byte))
    }

    pub fn ends_line(&self, end: u32) -> bool {
        self.byte_at(end).is_none()
    }

    pub fn report(&self, found: &mut Vec<Finding>, rule: &'static str, at: u32, message: &str) {
        found.push(self.file.finding(rule, at, message.to_owned()));
    }
}
