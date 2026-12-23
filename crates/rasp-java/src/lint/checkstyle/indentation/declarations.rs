use super::checker::{Checker, Parent, Place, Task, is_skipped, merged};
use super::levels::Levels;
use crate::ast::{Class, ClassKind, Data, Id, Method};
use crate::token::{Keyword, Token, TokenKind};
use std::rc::Rc;

impl Checker<'_, '_> {
    pub(super) fn members(&mut self, members: &[Id], levels: &Levels) {
        for id in members {
            self.tasks.push(Task::Member(*id, levels.clone()));
        }
    }

    pub(super) fn member(&mut self, id: Id, levels: &Levels) {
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
            self.block_children(id, open, close, &inner, false);
        }
    }

    fn enum_constant(&mut self, id: Id, levels: &Levels) {
        let Data::Variable(variable) = self.file.data(id) else {
            return;
        };
        self.annotations(variable.modifiers, None);
        let Some(init) = variable.init else {
            return;
        };
        let Data::NewClass { args, body, .. } = self.file.data(init) else {
            return;
        };
        let parent = Rc::new(Parent {
            line: usize::MAX,
            same: levels.clone(),
            call: levels.clone(),
            levels: levels.clone(),
            lambda: Levels::one(self.line_column(self.start(id)) + self.by.wrap),
            extra: None,
            is_call: true,
        });
        for id in args {
            self.nested(*id, &parent, Place::Plain);
        }
        if let Some(body) = body
            && let Data::Class(class) = self.file.data(*body)
        {
            let open = self.left_brace(*body).filter(|open| self.is_first(*open));
            let inner = match open {
                Some(open) => self.behind_brace(open, levels),
                None => levels.body(self.by),
            };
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

    fn modifier_lines(&self, from: u32, modifiers: Id) -> Vec<u32> {
        let Data::Modifiers { annotations, .. } = self.file.data(modifiers) else {
            return Vec::new();
        };
        let inside = |at: u32| {
            annotations
                .iter()
                .any(|id| self.start(*id) < at && at < self.end(*id))
        };
        self.first_tokens(from, self.end(modifiers))
            .iter()
            .map(|token| token.start)
            .filter(|at| !inside(*at))
            .collect()
    }

    pub(super) fn wrap_tokens(&self, id: Id, modifiers: Id, to: u32) -> Vec<Token> {
        let start = self.start(id);
        let mut lines = self.first_tokens(start, to);
        let Data::Modifiers { annotations, .. } = self.file.data(modifiers) else {
            return lines;
        };
        if annotations
            .first()
            .is_none_or(|id| self.start(*id) != start)
        {
            return lines;
        }
        let place = |lines: &[Token], line: usize| {
            lines.partition_point(|token| self.line(token.start) < line)
        };
        let first = place(&lines, self.line(start) + 1);
        let mut kept = vec![true; lines.len()];
        kept.iter_mut().take(first).for_each(|keep| *keep = false);
        let mut head = first;
        let mut group = None;
        let follows_type_parameters = |id: &Id| {
            let before = self.file.previous(self.start(*id));
            before.is_some_and(|token| self.file.token_text(token) == ">")
        };
        let mut annotations = annotations
            .iter()
            .filter(|id| !follows_type_parameters(id))
            .peekable();
        while let Some(id) = annotations.next() {
            let from = group.unwrap_or_else(|| self.start(*id));
            let end = self.annotation_end(*id);
            let last = self.file.previous(end).map_or(end, |token| token.start);
            let joined = annotations
                .peek()
                .is_some_and(|next| self.line(self.start(**next)) == self.line(last));
            group = joined.then_some(from);
            if joined {
                continue;
            }
            let line = self.line(from);
            let from = place(&lines, line);
            let after = place(&lines, self.line(last) + 1);
            let is_kept = lines
                .get(from)
                .is_some_and(|token| self.line(token.start) == line)
                && kept.get(from) == Some(&true);
            if is_kept {
                let through = after.min(lines.len() - 1);
                kept.iter_mut()
                    .take(through)
                    .skip(from)
                    .for_each(|keep| *keep = false);
            } else {
                kept.iter_mut()
                    .take(after)
                    .skip(from)
                    .for_each(|keep| *keep = false);
                while kept.get(head) == Some(&false) {
                    head += 1;
                }
                if let Some(kept) = kept.get_mut(head) {
                    *kept = false;
                }
            }
        }
        let mut kept = kept.into_iter();
        lines.retain(|_| kept.next().unwrap_or(true));
        lines
    }

    pub(super) fn next_token(&self, at: u32) -> u32 {
        self.file.next(at).map_or(at, |token| token.start)
    }

    fn annotations(&mut self, modifiers: Id, wrap: Option<i32>) {
        let Data::Modifiers { annotations, .. } = self.file.data(modifiers) else {
            return;
        };
        for id in annotations {
            if let Some(wrap) = wrap {
                self.annotation(*id, wrap);
            } else {
                self.annotation_arrays(*id);
            }
        }
    }

    pub(super) fn annotation_arrays(&mut self, id: Id) {
        let Data::Annotation { args, .. } = self.file.data(id) else {
            return;
        };
        let start = self.start(id);
        let parent = self.parent(start, &Levels::one(self.line_column(start)));
        for id in args {
            self.nested(*id, &parent, Place::Plain);
        }
    }

    fn declared_annotations(&mut self, declarations: &[Id]) {
        for id in declarations {
            if let Data::Variable(variable) = self.file.data(*id) {
                self.annotations(variable.modifiers, None);
            }
        }
    }

    fn annotation_end(&self, id: Id) -> u32 {
        let end = self.end(id);
        let last = self.file.previous(end);
        last.filter(|last| last.kind == TokenKind::Identifier && self.is_first(last.start))
            .and_then(|last| self.file.previous(last.start))
            .filter(|before| before.kind == TokenKind::Dot)
            .map_or(end, |dot| dot.end)
    }

    pub(super) fn annotation(&mut self, id: Id, wrap: i32) {
        let start = self.start(id);
        let end = self.annotation_end(id);
        let Data::Annotation { args, .. } = self.file.data(id) else {
            return;
        };
        let last = self.file.previous(end).map(|token| token.kind);
        if last != Some(TokenKind::RightParen) {
            if !self.is_joined(end) {
                self.wrapped(start, end, &[], 0);
            }
            return;
        }
        let mut skip = Vec::new();
        for id in args {
            skip.extend(self.array_ranges(*id));
            skip.extend(self.switch_ends(*id));
        }
        let mut skip = merged(skip);
        if let Some(open) = self
            .token_in(start, end, TokenKind::LeftParen)
            .filter(|open| self.is_first(*open) && self.is_joined(end))
        {
            skip.insert(0, (open, open + 1));
        }
        if let Some(close) = self
            .file
            .previous(end)
            .filter(|token| token.kind == TokenKind::RightParen)
        {
            skip.push((close.start, close.end));
            if !self.is_joined(end) {
                _ = self.aligned(close.start, &Levels::one(self.line_column(start)));
            }
        }
        for token in self.first_tokens(start, end) {
            if !is_skipped(&skip, token.start) {
                _ = self.aligned(token.start, &Levels::one(self.line_column(start) + wrap));
            }
        }
        self.annotation_arrays(id);
    }

    fn is_joined(&self, end: u32) -> bool {
        self.line(self.next_token(end)) == self.line(end.saturating_sub(1))
    }

    fn switch_ends(&self, root: Id) -> Vec<(u32, u32)> {
        let mut ends = Vec::new();
        self.file.ast.walk(root, &mut |id, _| {
            if let Data::SwitchExpression { .. } = self.file.data(id) {
                ends.extend(self.right_brace(id).map(|at| (at, at + 1)));
            }
            true
        });
        ends
    }

    pub(super) fn array_ranges(&self, root: Id) -> Vec<(u32, u32)> {
        let mut ranges = Vec::new();
        self.file.ast.walk(root, &mut |id, _| {
            let Data::NewArray { .. } = self.file.data(id) else {
                return true;
            };
            let end = self.end(id);
            if let Some(open) = self.token_in(self.start(id), end, TokenKind::LeftBrace) {
                ranges.push((open + 1, end));
            }
            false
        });
        ranges
    }

    pub(super) fn class(&mut self, id: Id, levels: &Levels) {
        let Data::Class(class) = self.file.data(id) else {
            return;
        };
        if class.kind == ClassKind::Implicit {
            let members = class.members.clone();
            self.members(&members, levels);
            return;
        }
        let start = self.start(id);
        if class.kind == ClassKind::Annotation {
            self.annotation_type(id, class, levels);
            return;
        }
        self.annotations(class.modifiers, Some(self.by.wrap));
        self.declared_annotations(&class.record_components);
        let mark = self.class_mark(start, class);
        if (self.is_first(start) || mark != start) && !levels.has(self.line_column(start)) {
            self.report(mark, &levels.describe());
        }
        let Some(open) = self.left_brace(id) else {
            return;
        };
        let from = self.after_annotations(id, class.modifiers);
        let modifiers = self.end(class.modifiers);
        if from != start && from < modifiers {
            self.exact_first(from, levels);
            for token in self.modifier_lines(from, class.modifiers) {
                self.exact(token, levels);
            }
        }
        if let Some((open, close)) = self.record_paren(class, from, open) {
            self.close_paren(open, close, levels);
        }
        let tokens = self.wrap_tokens(id, class.modifiers, open);
        self.wrapped_tokens(self.line_column(start), &tokens, &[], self.by.wrap);
        self.body(id, class, open, levels);
    }

    fn annotation_type(&mut self, id: Id, class: &Class<'_>, levels: &Levels) {
        let Data::Modifiers { annotations, .. } = self.file.data(class.modifiers) else {
            return;
        };
        self.annotations(class.modifiers, None);
        let Some(open) = self.left_brace(id) else {
            return;
        };
        let start = self.start(id);
        let tokens = self.file.tokens(start, open);
        let mark = tokens
            .windows(2)
            .find(|pair| {
                matches!(pair, [at, next] if at.kind == TokenKind::At
                    && next.kind == TokenKind::Keyword(Keyword::Interface))
            })
            .and_then(|pair| pair.first())
            .map_or(start, |at| at.start);
        if mark != start {
            self.exact_first(start, levels);
        }
        for token in self.modifier_lines(start, class.modifiers) {
            if token < mark {
                self.exact(token, levels);
            }
        }
        let last = self.file.previous(mark).map(|token| token.end);
        let bare = mark == start || annotations.last().map(|id| self.end(*id)) == last;
        _ = self.aligned(mark, levels);
        if bare {
            let inside: Vec<_> = annotations
                .iter()
                .map(|id| (self.start(*id) + 1, self.end(*id)))
                .collect();
            for token in self.first_tokens(start, open) {
                let is_loose = token.kind == TokenKind::Keyword(Keyword::Interface)
                    || is_skipped(&inside, token.start);
                if !is_loose {
                    _ = self.aligned(token.start, levels);
                }
            }
        }
        self.body(id, class, open, levels);
    }

    pub(super) fn body(&mut self, id: Id, class: &Class<'_>, open: u32, levels: &Levels) {
        let close = self.right_brace(id);
        let inner = self.braces(open, close, levels);
        self.members(&class.members, &inner);
    }

    pub(super) fn class_mark(&self, start: u32, class: &Class<'_>) -> u32 {
        let keyword = self.file.next(start);
        let bare = keyword.is_some_and(|token| {
            matches!(
                token.kind,
                TokenKind::Keyword(Keyword::Class | Keyword::Interface | Keyword::Enum)
            ) || (class.kind == ClassKind::Record && token.kind == TokenKind::Identifier)
        });
        let name = keyword.map_or(start, |token| self.next_token(token.end));
        if bare && self.line(name) == self.line(start) {
            name
        } else {
            start
        }
    }

    pub(super) fn method(&mut self, id: Id, method: &Method<'_>, levels: &Levels) {
        let start = self.start(id);
        if !self.is_qualified(start, method) {
            self.exact_first(start, levels);
        }
        self.annotations(method.modifiers, Some(self.by.wrap));
        let from = self.after_annotations(id, method.modifiers);
        let base = self.line_column(start);
        let end = method
            .body
            .map_or_else(|| self.end(id), |body| self.start(body));
        let open = if method.compact {
            None
        } else {
            self.parameters_start(from, end)
        };
        let close = open.and_then(|open| self.matching(open, end));
        let header = close.unwrap_or(end);
        let tokens = self.wrap_tokens(id, method.modifiers, header);
        let mut skip = self.brace_marks(from, header);
        let class = self.file.parent(id).map(|class| self.file.data(class));
        let is_element =
            matches!(class, Some(Data::Class(class)) if class.kind == ClassKind::Annotation);
        if !method.constructor && !is_element {
            skip.extend(open.map(|open| (open, open + 1)));
        }
        self.wrapped_tokens(base, &tokens, &merged(skip), self.by.wrap);
        if let (Some(open), Some(close), Some(_)) = (open, close, method.body) {
            let column = self.column(open);
            let is_block = self.is_first(open)
                && self.is_first(close)
                && column == self.column(close)
                && (!method.constructor || column >= levels.min() + self.by.wrap);
            if !is_block {
                self.exact_first(open, levels);
            }
            let levels = levels.clone().with(column + 1);
            let levels = if self.is_first(open) {
                levels.with(column)
            } else {
                levels
            };
            self.exact_first(close, &levels);
        }
        if let Some(close) = close {
            let brackets = self
                .file
                .tokens(close + 1, end)
                .iter()
                .take_while(|token| {
                    matches!(token.kind, TokenKind::LeftBracket | TokenKind::RightBracket)
                })
                .last();
            if let Some(last) = brackets {
                self.wrapped_from(base, close, last.end, &[], self.by.wrap);
            }
        }
        if let Some(last) = method.throws.last() {
            self.wrapped_from(
                self.line_column(from),
                header,
                self.end(*last),
                &[(header, header + 1)],
                self.by.throws,
            );
        }
        self.declared_annotations(&method.params);
        if let Some(value) = method.default_value {
            let parent = self.parent(start, levels);
            self.nested(value, &parent, Place::Result { switches: true });
        }
        if let Some(body) = method.body {
            let open = self.start(body);
            let close = self.right_brace(body);
            let inner = self.braces(open, close, levels);
            self.block_children(body, open, close, &inner, false);
        }
    }

    fn record_paren(&self, class: &Class<'_>, from: u32, to: u32) -> Option<(u32, u32)> {
        if class.kind != ClassKind::Record {
            return None;
        }
        let open = self.parameters_start(from, to)?;
        Some((open, self.matching(open, to)?))
    }

    fn brace_marks(&self, from: u32, end: u32) -> Vec<(u32, u32)> {
        self.file
            .tokens(from, end)
            .iter()
            .filter(|token| token.kind == TokenKind::RightBrace)
            .map(|token| (token.start, token.end))
            .collect()
    }

    #[expect(
        clippy::manual_let_else,
        reason = "the match shows both outcomes side by side"
    )]
    #[expect(
        clippy::match_same_arms,
        reason = "arms are listed by meaning and keep their order"
    )]
    fn is_qualified(&self, start: u32, method: &Method<'_>) -> bool {
        let mut id = match method.return_type {
            Some(id) => id,
            None => return false,
        };
        if self.start(id) != start {
            return false;
        }
        loop {
            id = match self.file.data(id) {
                Data::ArrayType { element } => *element,
                Data::AnnotatedType { ty, .. } => *ty,
                Data::ParameterizedType { ty, .. } => *ty,
                Data::MemberSelect { .. } => return true,
                _ => return false,
            }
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

    pub(super) fn variable(&mut self, id: Id, levels: &Levels) {
        let Data::Variable(variable) = self.file.data(id) else {
            return;
        };
        let start = self.start(id);
        let name = self.variable_name(id);
        let previous = self.file.previous(name);
        let later = previous.filter(|token| token.kind == TokenKind::Comma && token.start > start);
        if later.is_none() {
            self.annotations(variable.modifiers, Some(self.by.wrap));
        }
        let skip = variable.init.map_or_else(Vec::new, |init| {
            if let Data::NewArray { .. } = self.file.data(init) {
                let mut skip = self.array_ranges(init);
                skip.extend(self.exclusions(init));
                merged(skip)
            } else {
                self.exclusions(init)
            }
        });
        let end = self
            .file
            .previous(self.end(id))
            .filter(|token| matches!(token.kind, TokenKind::Semicolon | TokenKind::Comma))
            .map_or_else(|| self.end(id), |token| token.start);
        let tokens = if later.is_some() {
            self.later_tokens(start, name, end, variable.modifiers)
        } else {
            self.wrap_tokens(id, variable.modifiers, end)
        };
        let base = self.line_column(start);
        let (news, tokens): (Vec<_>, Vec<_>) = tokens
            .into_iter()
            .partition(|token| self.is_reference_to_new(token));
        self.wrapped_tokens(base, &news, &skip, 0);
        self.wrapped_tokens(base, &tokens, &skip, self.by.wrap);
        if let Some(init) = variable.init {
            let parent = self.parent(name, levels);
            self.nested(init, &parent, Place::Result { switches: true });
        }
    }

    fn later_tokens(&self, start: u32, name: u32, end: u32, modifiers: Id) -> Vec<Token> {
        let mut tokens = self.first_tokens(name, end);
        if self.line(name) != self.line(start) {
            let own = self.file.next(name);
            drop(tokens.splice(0..0, own));
        }
        let is_annotated = matches!(
            self.file.data(modifiers),
            Data::Modifiers { annotations, .. }
                if annotations.first().is_some_and(|id| self.start(*id) == start)
        );
        if is_annotated && !tokens.is_empty() {
            _ = tokens.remove(0);
        }
        tokens
    }

    pub(super) fn variable_name(&self, id: Id) -> u32 {
        let Data::Variable(variable) = self.file.data(id) else {
            return self.start(id);
        };
        let mut token = variable.init.map_or_else(
            || self.file.previous(self.end(id)),
            |init| {
                self.file
                    .previous(self.start(init))
                    .and_then(|assign| self.file.previous(assign.start))
            },
        );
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
