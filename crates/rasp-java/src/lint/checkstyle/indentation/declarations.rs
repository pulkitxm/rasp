use super::checker::{Checker, Parent, Task};
use super::levels::{Levels, STEP, WRAP};
use crate::ast::{Class, ClassKind, Data, Id, Method};
use crate::token::{Keyword, TokenKind};

impl Checker<'_, '_> {
    pub fn members(&mut self, members: &[Id], levels: &Levels) {
        for id in members {
            self.tasks.push(Task::Member(*id, levels.clone()));
        }
    }

    pub fn member(&mut self, id: Id, levels: &Levels) {
        let start = self.start(id);
        match self.file.data(id) {
            Data::Variable(variable) if variable.enum_constant => {
                self.enum_constant(id, levels);
            }
            Data::Variable(_) => {
                self.exact_first(start, levels);
                self.variable(id, levels);
            }
            Data::Class(_) => self.class(id, levels),
            Data::Method(method) => self.method(id, method, levels),
            Data::Block { is_static, .. } => {
                self.exact_first(start, levels);
                if *is_static {
                    self.initializer(id, levels);
                } else {
                    self.statement(id, levels);
                }
            }
            _ => {}
        }
    }

    fn initializer(&mut self, id: Id, levels: &Levels) {
        let close = self.right_brace(id);
        if let Some(open) = self.token_in(self.start(id), self.end(id), TokenKind::LeftBrace) {
            let inner = self.braces(open, close, levels);
            self.block_children(id, open, close, &inner);
        }
    }

    fn enum_constant(&mut self, id: Id, levels: &Levels) {
        let Data::Variable(variable) = self.file.data(id) else {
            return;
        };
        let Some(init) = variable.init else {
            return;
        };
        let Data::NewClass { args, body, .. } = self.file.data(init) else {
            return;
        };
        self.annotations(variable.modifiers);
        let parent = Parent {
            line: usize::MAX,
            levels: levels.plus(WRAP),
            lambda: levels.plus(WRAP),
        };
        for id in args {
            self.nested(*id, &parent);
        }
        if let Some(body) = body
            && let Data::Class(class) = self.file.data(*body)
        {
            let mut inner = levels.plus(STEP);
            if self
                .left_brace(*body)
                .is_some_and(|open| self.is_first(open))
            {
                inner = inner.union(&levels.plus(WRAP));
            }
            self.members(&class.members, &inner);
        }
    }

    fn after_annotations(&self, id: Id, modifiers: Id) -> u32 {
        let start = self.start(id);
        let Data::Modifiers { annotations, .. } = self.file.data(modifiers) else {
            return start;
        };
        let mut at = start;
        for annotation in annotations {
            if self.start(*annotation) != at {
                break;
            }
            at = self.next_token(self.end(*annotation));
        }
        at
    }

    fn token_kind(&self, at: u32) -> Option<TokenKind> {
        self.file.next(at).map(|token| token.kind)
    }

    fn next_token(&self, at: u32) -> u32 {
        self.file.next(at).map_or(at, |token| token.start)
    }

    fn annotations(&mut self, modifiers: Id) {
        let Data::Modifiers { annotations, .. } = self.file.data(modifiers) else {
            return;
        };
        for id in annotations {
            self.annotation(*id);
        }
    }

    fn annotation(&mut self, id: Id) {
        let start = self.start(id);
        let Data::Annotation { args, .. } = self.file.data(id) else {
            return;
        };
        let mut skip = Vec::new();
        for id in args {
            skip.extend(self.exclusions(*id));
        }
        self.wrapped(start, self.end(id), &skip, WRAP);
        let parent = Parent {
            line: self.line(start),
            levels: Levels::one(self.line_column(start) + STEP),
            lambda: Levels::one(self.line_column(start) + WRAP),
        };
        for id in args {
            self.nested(*id, &parent);
        }
    }

    pub fn class(&mut self, id: Id, levels: &Levels) {
        let Data::Class(class) = self.file.data(id) else {
            return;
        };
        if class.kind == ClassKind::Implicit {
            let members = class.members.clone();
            self.members(&members, levels);
            return;
        }
        let start = self.start(id);
        self.annotations(class.modifiers);
        if self.is_first(start) && !levels.has(self.line_column(start)) {
            let at = self.class_mark(start, class);
            self.report(at, &levels.describe());
        }
        let Some(open) = self.left_brace(id) else {
            return;
        };
        let from = self.after_annotations(id, class.modifiers);
        if from != start {
            if class.kind == ClassKind::Annotation && self.token_kind(from) == Some(TokenKind::At) {
                self.at_least(from, levels.min());
            } else if self.start(class.modifiers) < self.end(class.modifiers)
                && from < self.end(class.modifiers)
            {
                self.exact_first(from, levels);
            }
        }
        self.wrapped_from(self.line_column(start), from, open, &[], WRAP);
        self.body(id, class, open, levels);
    }

    pub fn body(&mut self, id: Id, class: &Class<'_>, open: u32, levels: &Levels) {
        let close = self.right_brace(id);
        let inner = self.braces(open, close, levels);
        self.members(&class.members, &inner);
    }

    fn class_mark(&self, start: u32, class: &Class<'_>) -> u32 {
        let keyword = self.file.next(start);
        let bare = keyword.is_some_and(|token| {
            matches!(
                token.kind,
                TokenKind::Keyword(Keyword::Class | Keyword::Interface | Keyword::Enum)
            ) || (class.kind == ClassKind::Record && token.kind == TokenKind::Identifier)
        });
        if bare {
            keyword.map_or(start, |token| self.next_token(token.end))
        } else {
            start
        }
    }

    pub fn method(&mut self, id: Id, method: &Method<'_>, levels: &Levels) {
        let start = self.start(id);
        self.exact_first(start, levels);
        self.annotations(method.modifiers);
        let from = self.after_annotations(id, method.modifiers);
        let base = self.line_column(start);
        let end = method.body.map_or(self.end(id), |body| self.start(body));
        let open = if method.compact {
            None
        } else {
            self.parameters_start(from, end)
        };
        let close = open.and_then(|open| self.matching(open, end));
        let header = close.unwrap_or(end);
        self.wrapped_from(base, from, header, &[], WRAP);
        if let (Some(open), Some(close), Some(_)) = (open, close, method.body) {
            self.close_paren(open, close, levels);
        }
        if let Some(last) = method.throws.last() {
            self.wrapped_from(
                self.line_column(from),
                header,
                self.end(*last),
                &[(header, header + 1)],
                WRAP,
            );
        }
        for param in &method.params {
            if let Data::Variable(variable) = self.file.data(*param) {
                self.annotations(variable.modifiers);
            }
        }
        if let Some(value) = method.default_value {
            let parent = Parent {
                line: self.line(self.start(value)),
                levels: levels.plus(WRAP),
                lambda: Levels::one(base + WRAP),
            };
            self.nested(value, &parent);
        }
        if let Some(body) = method.body {
            let open = self.start(body);
            let close = self.right_brace(body);
            let inner = self.braces(open, close, levels);
            self.block_children(body, open, close, &inner);
        }
    }

    fn parameters_start(&self, from: u32, end: u32) -> Option<u32> {
        let tokens = self.file.tokens(from, end);
        let mut in_annotation = false;
        let mut depth = 0_usize;
        for (index, token) in tokens.iter().enumerate() {
            match token.kind {
                TokenKind::At => in_annotation = depth == 0,
                TokenKind::LeftParen => {
                    if depth == 0 && !in_annotation {
                        return Some(token.start);
                    }
                    depth += 1;
                }
                TokenKind::RightParen => {
                    depth = depth.saturating_sub(1);
                    in_annotation = false;
                }
                TokenKind::Identifier | TokenKind::Dot => {}
                _ if index > 0 => in_annotation = false,
                _ => {}
            }
            if in_annotation
                && token.kind == TokenKind::Identifier
                && tokens
                    .get(index + 1)
                    .is_none_or(|next| !matches!(next.kind, TokenKind::Dot | TokenKind::LeftParen))
            {
                in_annotation = false;
            }
        }
        None
    }

    pub fn variable(&mut self, id: Id, levels: &Levels) {
        let Data::Variable(variable) = self.file.data(id) else {
            return;
        };
        let start = self.start(id);
        let name = self.variable_name(id);
        let previous = self.file.previous(name);
        let later = previous.filter(|token| token.kind == TokenKind::Comma && token.start > start);
        let from = if let Some(comma) = later {
            comma.start
        } else {
            self.annotations(variable.modifiers);
            self.after_annotations(id, variable.modifiers)
        };
        let skip = variable
            .init
            .map(|init| self.exclusions(init))
            .unwrap_or_default();
        self.wrapped_from(self.line_column(start), from, self.end(id), &skip, WRAP);
        if let Some(init) = variable.init {
            let parent = Parent {
                line: self.line(name),
                levels: levels.plus(WRAP),
                lambda: Levels::one(self.line_column(name) + WRAP),
            };
            self.nested(init, &parent);
        }
    }

    pub fn variable_name(&self, id: Id) -> u32 {
        let Data::Variable(variable) = self.file.data(id) else {
            return self.start(id);
        };
        let mut token = match variable.init {
            Some(init) => self
                .file
                .previous(self.start(init))
                .and_then(|assign| self.file.previous(assign.start)),
            None => self.file.previous(self.end(id)),
        };
        while let Some(found) = token {
            if !matches!(
                found.kind,
                TokenKind::LeftBracket | TokenKind::RightBracket | TokenKind::Semicolon
            ) {
                return found.start;
            }
            token = self.file.previous(found.start);
        }
        self.start(id)
    }
}
