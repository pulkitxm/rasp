use super::sheet::Sheet;
use crate::ast::{Class, ClassKind, Data, Id, Method, UnaryOp, Variable};
use crate::lint::checkstyle::tree::Kind;
use crate::lint::{File, Finding};
use crate::token::{Token, TokenKind};

const RULE: &str = "EmptyLineSeparator";

pub(crate) struct Settings {
    pub listed: Vec<Kind>,
    pub allows_many: bool,
    pub allows_close_fields: bool,
    pub is_exact: bool,
}

#[derive(Clone, Copy)]
struct Part {
    at: u32,
    plain: bool,
}

struct Gaps<'c, 'f, 's> {
    settings: &'c Settings,
    sheet: &'c Sheet<'f, 's>,
    file: &'f File<'s>,
    filled: Vec<u32>,
    comment_lines: Vec<(usize, bool)>,
}

const GOOGLE: [Kind; 13] = [
    Kind::PackageDef,
    Kind::Import,
    Kind::StaticImport,
    Kind::ClassDef,
    Kind::InterfaceDef,
    Kind::EnumDef,
    Kind::StaticInit,
    Kind::InstanceInit,
    Kind::MethodDef,
    Kind::CtorDef,
    Kind::VariableDef,
    Kind::RecordDef,
    Kind::CompactCtorDef,
];

pub(super) fn check(sheet: &Sheet<'_, '_>, found: &mut Vec<Finding>) {
    let settings = Settings {
        listed: GOOGLE.to_vec(),
        allows_many: false,
        allows_close_fields: true,
        is_exact: false,
    };
    check_with(sheet, &settings, found);
}

pub(super) fn check_with(sheet: &Sheet<'_, '_>, settings: &Settings, found: &mut Vec<Finding>) {
    let gaps = Gaps::new(sheet, settings);
    gaps.top_level(found);
    for (id, node) in gaps.file.nodes() {
        match &node.data {
            Data::Class(class) => {
                let closed = class.kind != ClassKind::Implicit;
                gaps.siblings(&class.members, closed, found);
                if gaps.is_listed(id) {
                    gaps.gap_before(id, found);
                    gaps.parts(&gaps.class_parts(id, class), found);
                }
            }
            Data::Method(method) if gaps.is_listed(id) => {
                gaps.gap_before(id, found);
                gaps.parts(&gaps.method_parts(id, method), found);
            }
            Data::Variable(variable) if gaps.is_declaration(id, variable) => {
                if gaps.is_listed(id) {
                    gaps.gap_before(id, found);
                }
                if gaps.has_kind(Kind::VariableDef) {
                    let parts = gaps.variable_parts(id, variable, gaps.is_member(id));
                    gaps.parts(&parts, found);
                }
            }
            Data::Block { statements, .. } => {
                if gaps.is_listed(id) {
                    gaps.gap_before(id, found);
                }
                gaps.siblings(statements, true, found);
            }
            Data::Case { statements, .. } => gaps.siblings(statements, false, found),
            _ => {}
        }
    }
}

impl<'c, 'f, 's> Gaps<'c, 'f, 's> {
    fn new(sheet: &'c Sheet<'f, 's>, settings: &'c Settings) -> Self {
        let file = sheet.file;
        let mut filled = vec![0];
        let mut count = 0;
        for index in 0..file.line_count() {
            count += u32::from(!file.line_text(index).trim().is_empty());
            filled.push(count);
        }
        let mut gaps = Self {
            settings,
            sheet,
            file,
            filled,
            comment_lines: Vec::new(),
        };
        gaps.comment_lines = file
            .lexed
            .comments
            .iter()
            .filter(|comment| {
                gaps.is_far(file.line_index(comment.start)) && file.is_first_on_line(comment.start)
            })
            .map(|comment| {
                let block = file.text(comment.start, comment.end).starts_with("/*");
                (file.line_index(comment.start), block)
            })
            .collect();
        gaps
    }

    fn blank_lines(&self, from: usize, to: usize) -> usize {
        let count = |line: usize| self.filled.get(line).copied().unwrap_or_default();
        let filled = count(to).saturating_sub(count(from));
        to.saturating_sub(from).saturating_sub(filled as usize)
    }

    fn is_far(&self, line: usize) -> bool {
        !self.settings.allows_many && line >= 2 && self.blank_lines(line - 2, line) == 2
    }

    fn has_kind(&self, kind: Kind) -> bool {
        self.settings.listed.contains(&kind)
    }

    fn kind_of(&self, id: Id) -> Option<Kind> {
        Some(match self.file.data(id) {
            Data::Class(class) => match class.kind {
                ClassKind::Class => Kind::ClassDef,
                ClassKind::Interface => Kind::InterfaceDef,
                ClassKind::Enum => Kind::EnumDef,
                ClassKind::Record => Kind::RecordDef,
                _ => return None,
            },
            Data::Method(method) if method.compact => Kind::CompactCtorDef,
            Data::Method(method) if method.constructor => Kind::CtorDef,
            Data::Method(_) => Kind::MethodDef,
            Data::Variable(_) => Kind::VariableDef,
            Data::Block {
                is_static: true, ..
            } => Kind::StaticInit,
            Data::Block { .. } => Kind::InstanceInit,
            Data::Import {
                is_module: true, ..
            } => Kind::ModuleImport,
            Data::Import {
                is_static: true, ..
            } => Kind::StaticImport,
            Data::Import { .. } => Kind::Import,
            _ => return None,
        })
    }

    fn comment_line(&self, line: usize) -> Option<bool> {
        let at = self
            .comment_lines
            .binary_search_by_key(&line, |(line, _)| *line)
            .ok()?;
        self.comment_lines.get(at).map(|(_, block)| *block)
    }

    fn report(&self, at: u32, found: &mut Vec<Finding>) {
        let message = "Put exactly one empty line here";
        self.sheet.report(found, RULE, at, message);
    }

    fn owns_no_comments(&self, kind: TokenKind, next: Option<Id>) -> bool {
        kind == TokenKind::Semicolon
            || next.is_some_and(|next| match self.file.data(next) {
                Data::Block { is_static, .. } => *is_static || !self.is_member(next),
                Data::If { .. }
                | Data::While { .. }
                | Data::DoWhile { .. }
                | Data::For { .. }
                | Data::ForEach { .. }
                | Data::Switch { .. }
                | Data::Synchronized { .. }
                | Data::Try { .. }
                | Data::Return { .. }
                | Data::Throw { .. }
                | Data::Break { .. }
                | Data::Continue { .. }
                | Data::Assert { .. } => true,
                Data::ExpressionStatement { expr } => matches!(
                    self.file.data(*expr),
                    Data::MethodInvocation { select, .. }
                        if matches!(self.file.data(*select), Data::Identifier { .. })
                            && self.sheet.is_constructor(*select)
                ),
                _ => false,
            })
    }

    fn separate_next(&self, from: u32, next: Token, id: Option<Id>, found: &mut Vec<Finding>) {
        let at = self.next_anchor(next.kind, next.start, id);
        let second = self
            .comments_before(next.start)
            .nth(1)
            .filter(|_| self.owns_no_comments(next.kind, id));
        let first = self.file.line_index(from.saturating_sub(1)) + 1;
        let last = self.file.line_index(second.unwrap_or(at));
        if self.blank_lines(first, last) == 0 {
            self.report(at, found);
        }
    }

    fn separate(&self, from: u32, at: u32, found: &mut Vec<Finding>) {
        let first = self.file.line_index(from.saturating_sub(1)) + 1;
        if self.blank_lines(first, self.file.line_index(at)) == 0 {
            self.report(at, found);
        }
    }

    fn comments_before(&self, at: u32) -> impl Iterator<Item = u32> {
        let from = self.file.previous(at).map_or(0, |token| token.end);
        let comments = &self.file.lexed.comments;
        let first = comments.partition_point(|comment| comment.start < from);
        let last = comments.partition_point(|comment| comment.start < at);
        let comments = comments.get(first..last).unwrap_or_default();
        comments.iter().map(|comment| comment.start)
    }

    fn is_import(&self, id: Id) -> bool {
        matches!(
            self.file.data(id),
            Data::Import {
                is_module: false,
                ..
            }
        )
    }

    fn is_member(&self, id: Id) -> bool {
        let parent = self.file.parent(id).map(|parent| self.file.data(parent));
        matches!(parent, Some(Data::Class(_)))
    }

    fn is_declaration(&self, id: Id, variable: &Variable<'_>) -> bool {
        if variable.enum_constant || variable.receiver_name.is_some() {
            return false;
        }
        match self.file.parent(id).map(|parent| self.file.data(parent)) {
            Some(Data::Class(class)) => !self.is_component(id, class),
            Some(
                Data::Block { .. } | Data::Case { .. } | Data::For { .. } | Data::ForEach { .. },
            ) => true,
            _ => false,
        }
    }

    fn is_component(&self, id: Id, class: &Class<'_>) -> bool {
        let last = class.record_components.last();
        last.is_some_and(|last| self.file.ast[id].start <= self.file.ast[*last].start)
    }

    fn is_listed(&self, id: Id) -> bool {
        self.kind_of(id).is_some_and(|kind| self.has_kind(kind)) && self.is_separated(id)
    }

    fn is_separated(&self, id: Id) -> bool {
        match self.file.data(id) {
            Data::Class(class) => {
                let named = !class.name.is_empty();
                named && !matches!(class.kind, ClassKind::Annotation | ClassKind::Implicit)
            }
            Data::Method(_) => {
                let parent = self.file.parent(id).map(|parent| self.file.data(parent));
                !matches!(parent, Some(Data::Class(class)) if class.kind == ClassKind::Annotation)
            }
            Data::Variable(variable) => {
                let parent = self.file.parent(id).map(|parent| self.file.data(parent));
                let named = matches!(
                    parent,
                    Some(Data::Class(class))
                        if class.kind == ClassKind::Implicit || !class.name.is_empty()
                );
                named && self.is_declaration(id, variable)
            }
            Data::Block { .. } => self.is_member(id),
            _ => matches!(self.file.data(id), Data::Import { .. }),
        }
    }

    fn type_anchor(&self, id: Id) -> u32 {
        let mut id = id;
        loop {
            match self.file.data(id) {
                Data::ArrayType { element } => id = *element,
                Data::ParameterizedType { ty, .. } => id = *ty,
                Data::AnnotatedType { ty, .. } if self.settings.is_exact => {
                    id = *ty;
                }
                Data::MemberSelect { expr, .. } => {
                    let dot = self.file.next(self.file.ast[*expr].end);
                    return dot.map_or(self.file.ast[id].start, |dot| dot.start);
                }
                _ => return self.file.ast[id].start,
            }
        }
    }

    fn declared_type(&self, id: Id) -> Option<Id> {
        match self.file.data(id) {
            Data::Method(method) => method.return_type,
            Data::Variable(variable) => variable.ty,
            _ => None,
        }
    }

    fn anchor(&self, id: Id) -> u32 {
        let start = self.file.ast[id].start;
        let modifiers = match self.file.data(id) {
            Data::Method(method) if method.type_params.is_empty() => method.modifiers,
            Data::Variable(variable) => variable.modifiers,
            Data::ExpressionStatement { expr } => {
                let index = match self.file.data(*expr) {
                    Data::Unary {
                        op: UnaryOp::PostIncrement | UnaryOp::PostDecrement,
                        ..
                    } => self
                        .file
                        .token_index(self.file.ast[*expr].end)
                        .saturating_sub(1),
                    Data::MethodInvocation { select, .. } if self.sheet.is_constructor(*select) => {
                        let end = self.file.ast[*select].end;
                        self.file.token_index(end).saturating_sub(1)
                    }
                    _ => self.sheet.operator_of(*expr),
                };
                return self.sheet.token(index).map_or(start, |token| token.start);
            }
            Data::Labeled { .. } => {
                let colon = self.sheet.token(self.file.token_index(start) + 1);
                return colon.map_or(start, |colon| colon.start);
            }
            Data::Class(class) if class.kind == ClassKind::Implicit => {
                return class
                    .members
                    .first()
                    .map_or(start, |member| self.anchor(*member));
            }
            _ => return start,
        };
        let modifiers = &self.file.ast[modifiers];
        match self.declared_type(id) {
            Some(ty) if modifiers.start == modifiers.end => self.type_anchor(ty),
            _ => start,
        }
    }

    fn top_level(&self, found: &mut Vec<Finding>) {
        let Data::CompilationUnit {
            package,
            imports,
            types,
            module,
        } = self.file.data(self.file.root)
        else {
            return;
        };
        let first_type = types.first().or(module.as_ref()).copied();
        if let Some(package) = package
            && self.has_kind(Kind::PackageDef)
        {
            let types: Vec<Id> = types.iter().chain(module).copied().collect();
            self.package(*package, imports, &types, found);
        }
        for id in imports {
            if !self.is_listed(*id) {
                continue;
            }
            self.gap_before(*id, found);
            let start = self.file.ast[*id].start;
            if self.is_block_line(start) {
                self.report(start, found);
            }
            let end = self.file.ast[*id].end;
            if let Some(next) = self.file.next(end) {
                let is_import = imports
                    .binary_search_by_key(&next.start, |id| self.file.ast[*id].start)
                    .is_ok();
                if !is_import || next.kind == TokenKind::Semicolon {
                    self.separate_next(end, next, first_type, found);
                }
            }
        }
        self.siblings(types, false, found);
    }

    fn next_anchor(&self, kind: TokenKind, start: u32, next: Option<Id>) -> u32 {
        match next {
            Some(next) if kind != TokenKind::Semicolon && self.file.ast[next].start == start => {
                self.anchor(next)
            }
            _ => start,
        }
    }

    fn has_plain_modifier(&self, id: Id) -> bool {
        let modifiers = match self.file.data(id) {
            Data::Class(class) => class.modifiers,
            Data::Method(method) => method.modifiers,
            Data::Variable(variable) => variable.modifiers,
            _ => return false,
        };
        let modifiers = &self.file.ast[modifiers];
        let first = self.sheet.kind(self.file.token_index(modifiers.start));
        modifiers.start < modifiers.end && first != TokenKind::At
    }

    fn follows_doc(&self, at: u32) -> bool {
        let last = self.comments_before(at).last();
        let text = last.map(|start| self.file.text(start, at).trim_end());
        text.is_some_and(|text| text.starts_with("/**") && text != "/**/")
    }

    fn package(&self, id: Id, imports: &[Id], types: &[Id], found: &mut Vec<Finding>) {
        let Data::Package {
            annotations, name, ..
        } = self.file.data(id)
        else {
            return;
        };
        let start = self
            .file
            .previous(self.file.ast[*name].start)
            .map_or(self.file.ast[id].start, |keyword| keyword.start);
        let line = self.file.line_index(start);
        let documented = self.file.path.ends_with("package-info.java")
            && (!annotations.is_empty() || self.follows_doc(start));
        let close = !documented && line > 0 && self.blank_lines(line - 1, line) == 0;
        if close || self.is_far(line) {
            self.report(start, found);
        }
        if annotations.is_empty() {
            self.comments(start, found);
        }
        let end = self.file.ast[id].end;
        let Some(next) = self.file.next(end) else {
            return;
        };
        let from = self.file.line_index(end.saturating_sub(1));
        let line = |at: u32| self.file.line_index(at);
        let nodes: Vec<Id> = imports.iter().chain(types).copied().collect();
        let node_at = |at: u32| {
            let index = nodes.binary_search_by_key(&at, |id| self.file.ast[*id].start);
            index.ok().and_then(|index| nodes.get(index)).copied()
        };
        let mut token = next;
        while line(token.start) == from {
            let end = node_at(token.start).map_or(token.end, |id| self.file.ast[id].end);
            match self.file.next(end) {
                Some(after) => token = after,
                None => break,
            }
        }
        let node = node_at(token.start);
        let is_import = |id: Id| {
            matches!(
                self.file.data(id),
                Data::Import { .. } | Data::EmptyStatement
            )
        };
        let comment = self
            .comments_before(token.start)
            .filter(|_| node.is_none_or(|id| is_import(id) || self.has_plain_modifier(id)))
            .find(|comment| line(*comment) > from);
        let at = comment.unwrap_or_else(|| node.map_or(token.start, |id| self.anchor(id)));
        let first = node_at(next.start);
        let first_at = first.map_or(next.start, |id| self.anchor(id));
        if line(next.start) == from {
            let close = line(at) == from + 1;
            self.report(if close { at } else { first_at }, found);
        } else {
            self.separate(end, at, found);
            if first.is_some_and(|id| !is_import(id)) {
                self.separate(end, first_at, found);
            }
        }
    }

    fn siblings(&self, nodes: &[Id], closed: bool, found: &mut Vec<Finding>) {
        for (index, id) in nodes.iter().enumerate() {
            if !self.is_listed(*id) {
                continue;
            }
            let field = matches!(self.file.data(*id), Data::Variable(_));
            let end = self.file.ast[*id].end;
            let last = self.sheet.token(self.file.token_index(end).wrapping_sub(1));
            if field && last.is_none_or(|last| last.kind != TokenKind::Semicolon) {
                continue;
            }
            let Some(next) = self.file.next(end) else {
                continue;
            };
            let after = nodes.get(index + 1).copied();
            if next.kind == TokenKind::RightBrace && after.is_none() {
                if let Some(last) = last
                    && closed
                    && !field
                    && self.is_far(self.file.line_index(next.start))
                {
                    self.report(last.start, found);
                }
                continue;
            }
            if after.is_none() && next.kind != TokenKind::Semicolon {
                continue;
            }
            let fields = field
                && self.settings.allows_close_fields
                && next.kind != TokenKind::Semicolon
                && after.is_some_and(|after| matches!(self.file.data(after), Data::Variable(_)));
            if !fields {
                let shared = matches!(
                    self.file.data(*id),
                    Data::Variable(variable) if self.is_later_declarator(*id, variable)
                );
                let last = last.filter(|_| shared);
                let before = last.and_then(|last| self.file.previous(last.start));
                let end = before.map_or(end, |before| before.end);
                let end = match self.file.data(*id) {
                    Data::Variable(variable) if shared && self.settings.is_exact => {
                        self.value_start(*id, variable).unwrap_or(end)
                    }
                    _ => end,
                };
                self.separate_next(end, next, after, found);
            }
        }
    }

    fn value_start(&self, id: Id, variable: &Variable<'_>) -> Option<u32> {
        let start = match variable.init {
            Some(init) => self.sheet.token(self.sheet.operator_of(init))?.start,
            None => self.variable_name(id, variable)?,
        };
        Some(start + 1)
    }

    fn comments(&self, at: u32, found: &mut Vec<Finding>) {
        for comment in self.comments_before(at) {
            let line = self.file.line_index(comment);
            if self.comment_line(line).is_some() {
                self.report(comment, found);
            }
        }
        if self.is_block_line(at) {
            self.report(at, found);
        }
    }

    fn is_block_line(&self, at: u32) -> bool {
        self.comment_line(self.file.line_index(at)) == Some(true)
    }

    fn is_later_declarator(&self, id: Id, variable: &Variable<'_>) -> bool {
        let Some(name) = self.variable_name(id, variable) else {
            return false;
        };
        self.file
            .previous(name)
            .is_some_and(|before| before.kind == TokenKind::Comma)
    }

    fn gap_before(&self, id: Id, found: &mut Vec<Finding>) {
        let start = self.file.ast[id].start;
        let at = self.anchor(id);
        let is_far = |at: u32| self.is_far(self.file.line_index(at));
        let first = self.file.next(start).map(|token| token.kind);
        let ty = self.declared_type(id);
        if self.is_import(id) || matches!(self.file.data(id), Data::Block { .. }) {
            self.comments(start, found);
        }
        let mut far = is_far(at);
        if let Some(ty) = ty {
            let holds_comments = self.type_anchor(ty) == self.file.ast[ty].start;
            let shares_type = self
                .sheet
                .previous_kind(self.file.token_index(self.file.ast[id].end))
                == TokenKind::Comma;
            far |= is_far(self.type_anchor(ty)) || self.breaks_type(ty);
            far |= holds_comments
                && self
                    .comments_before(self.file.ast[ty].start)
                    .any(|comment| self.is_far_comment(comment) || shares_type && is_far(comment));
            if first == Some(TokenKind::At) {
                let line = self.file.line_index(start);
                far |= line > 0
                    && self.blank_lines(line - 1, line) == 0
                    && self
                        .comments_before(start)
                        .next()
                        .is_some_and(|comment| self.is_far_comment(comment));
            }
        }
        if far {
            self.report(at, found);
        }
    }

    fn is_far_comment(&self, comment: u32) -> bool {
        let line = self.file.line_index(comment);
        let before = self.file.previous(comment);
        self.is_far(line)
            && before.is_none_or(|before| self.file.line_index(before.end.saturating_sub(1)) < line)
    }

    fn breaks_type(&self, id: Id) -> bool {
        let is_far = |at: u32| self.is_far(self.file.line_index(at));
        let follows_far = |at: u32| self.comments_before(at).any(|at| self.is_far_comment(at));
        let mut id = id;
        loop {
            match self.file.data(id) {
                Data::ArrayType { element } => {
                    let close = self
                        .file
                        .token_index(self.file.ast[id].end)
                        .saturating_sub(1);
                    let open = self.sheet.token(self.sheet.partner(close));
                    let open = open.filter(|open| open.kind == TokenKind::LeftBracket);
                    if open.is_some_and(|open| is_far(open.start) || follows_far(open.start)) {
                        return true;
                    }
                    id = *element;
                }
                Data::ParameterizedType { ty, .. } => {
                    let open = self.file.next(self.file.ast[*ty].end);
                    if open.is_some_and(|open| is_far(open.start)) {
                        return true;
                    }
                    id = *ty;
                }
                Data::MemberSelect { .. } => return follows_far(self.type_anchor(id)),
                _ => return false,
            }
        }
    }

    fn parts(&self, parts: &[Part], found: &mut Vec<Finding>) {
        for part in parts {
            if part.plain {
                self.comments(part.at, found);
            } else if self.is_block_line(part.at) {
                self.report(part.at, found);
            }
        }
    }

    fn modifier_parts(&self, id: Id, parts: &mut Vec<Part>) {
        let Data::Modifiers { annotations, .. } = self.file.data(id) else {
            return;
        };
        let node = &self.file.ast[id];
        let mut annotations = annotations.iter().map(|id| &self.file.ast[*id]).peekable();
        let mut hidden = node.start;
        for token in self.file.tokens(node.start, node.end) {
            if token.start < hidden {
                continue;
            }
            let annotation = annotations.next_if(|annotation| annotation.start == token.start);
            if let Some(annotation) = annotation {
                hidden = annotation.end;
            } else if token.kind == TokenKind::Operator {
                hidden = token.end + 1;
                continue;
            }
            parts.push(Part {
                at: token.start,
                plain: annotation.is_none(),
            });
        }
    }

    fn headline_parts(&self, from: u32, to: u32, skipped: &[(u32, u32)], parts: &mut Vec<Part>) {
        let mut skipped = skipped.iter().copied().peekable();
        let mut hidden = from;
        for token in self.file.tokens(from, to) {
            if token.start < hidden {
                continue;
            }
            if let Some((_, end)) = skipped.next_if(|(start, _)| *start == token.start) {
                hidden = end;
                continue;
            }
            let plain = match token.kind {
                TokenKind::Operator if self.file.token_text(*token) == "<" => false,
                TokenKind::Operator
                | TokenKind::Comma
                | TokenKind::LeftBracket
                | TokenKind::RightBracket => continue,
                _ => true,
            };
            parts.push(Part {
                at: token.start,
                plain,
            });
        }
    }

    fn element(&self, id: Id) -> Id {
        let mut id = id;
        while let Data::ArrayType { element } = self.file.data(id) {
            id = *element;
        }
        id
    }

    fn range(&self, id: Id) -> (u32, u32) {
        (self.file.ast[id].start, self.file.ast[id].end)
    }

    fn list_part(&self, first: Option<Id>, close: Option<u32>, parts: &mut Vec<Part>) {
        if let Some(at) = first.map(|first| self.anchor(first)).or(close) {
            parts.push(Part { at, plain: false });
        }
    }

    fn class_parts(&self, id: Id, class: &Class<'_>) -> Vec<Part> {
        let mut parts = Vec::new();
        if self.comment_lines.is_empty() {
            return parts;
        }
        self.modifier_parts(class.modifiers, &mut parts);
        let start = self.file.ast[class.modifiers].end;
        let start = start.max(self.file.ast[id].start);
        let open = self.file.body_start(id).unwrap_or(start);
        let mut skipped = Vec::new();
        for ids in [&class.type_params, &class.record_components] {
            skipped.extend(ids.iter().map(|id| self.range(*id)));
        }
        skipped.extend(class.extends.map(|id| self.range(id)));
        for ids in [&class.implements, &class.permits] {
            skipped.extend(ids.iter().map(|id| self.range(*id)));
        }
        skipped.sort_unstable();
        self.headline_parts(start, open, &skipped, &mut parts);
        self.list_part(class.record_components.first().copied(), None, &mut parts);
        parts.push(Part {
            at: open,
            plain: false,
        });
        parts
    }

    fn method_parts(&self, id: Id, method: &Method<'_>) -> Vec<Part> {
        let mut parts = Vec::new();
        if self.comment_lines.is_empty() {
            return parts;
        }
        self.modifier_parts(method.modifiers, &mut parts);
        let node = &self.file.ast[id];
        let start = self.file.ast[method.modifiers].end.max(node.start);
        let end = method
            .body
            .map_or(node.end, |body| self.file.ast[body].start + 1);
        let mut skipped: Vec<_> = method
            .type_params
            .iter()
            .chain(&method.return_type)
            .chain(&method.receiver)
            .chain(&method.params)
            .chain(&method.throws)
            .map(|id| self.range(self.element(*id)))
            .collect();
        skipped.sort_unstable();
        self.headline_parts(start, end, &skipped, &mut parts);
        if let Some(ty) = method.return_type {
            let at = self.type_anchor(ty);
            parts.push(Part { at, plain: false });
        }
        let first = method.receiver.or_else(|| method.params.first().copied());
        self.list_part(first, None, &mut parts);
        parts
    }

    fn variable_name(&self, id: Id, variable: &Variable<'_>) -> Option<u32> {
        let from = self.file.ast[variable.modifiers].end;
        let from = from.max(self.file.ast[id].start);
        let to = variable
            .init
            .map_or(self.file.ast[id].end, |init| self.file.ast[init].start);
        let last = self.file.token_index(to);
        let first = self.file.token_index(from);
        (first..last)
            .rev()
            .filter_map(|index| self.sheet.token(index))
            .find(|token| {
                token.kind == TokenKind::Identifier && self.file.token_text(*token) == variable.name
            })
            .map(|token| token.start)
    }

    fn variable_parts(&self, id: Id, variable: &Variable<'_>, field: bool) -> Vec<Part> {
        let mut parts = Vec::new();
        if self.comment_lines.is_empty() {
            return parts;
        }
        if !self.is_later_declarator(id, variable) {
            self.modifier_parts(variable.modifiers, &mut parts);
            if let Some(ty) = variable.ty {
                let at = self.type_anchor(ty);
                parts.push(Part { at, plain: false });
            }
        }
        if let Some(at) = self.variable_name(id, variable) {
            parts.push(Part { at, plain: true });
        }
        if let Some(init) = variable.init
            && let Some(equal) = self.file.previous(self.file.ast[init].start)
        {
            let at = equal.start;
            parts.push(Part { at, plain: true });
        }
        let last = self.file.previous(self.file.ast[id].end);
        if let Some(last) = last
            && field
            && last.kind == TokenKind::Semicolon
        {
            let at = last.start;
            parts.push(Part { at, plain: true });
        }
        parts
    }
}
