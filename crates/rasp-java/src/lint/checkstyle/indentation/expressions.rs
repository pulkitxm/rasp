use super::checker::{Checker, Parent, Place, Task, is_skipped, merged};
use super::levels::Levels;
use crate::ast::{Data, Id};
use crate::lint::File;
use crate::token::{Keyword, Token, TokenKind};
use std::rc::Rc;

impl Checker<'_, '_> {
    fn visit(&self, root: Id, mut enter: impl FnMut(Id) -> bool) {
        self.file.ast.walk(root, &mut |id, _| enter(id));
    }

    pub fn exclusions(&self, root: Id) -> Vec<(u32, u32)> {
        let mut skip = Vec::new();
        self.visit(root, |id| {
            let node = &self.file.ast[id];
            match &node.data {
                Data::Block { .. } => {
                    skip.push((node.start, node.end));
                    false
                }
                Data::NewClass { body, .. } => {
                    let start = self.new_start(id);
                    skip.push((start, start + 1));
                    if let Some(open) = body.and_then(|body| self.left_brace(body)) {
                        skip.push((open, node.end));
                    }
                    true
                }
                Data::NewArray { ty, .. } => {
                    if ty.is_some() {
                        skip.push((node.start, node.start + 1));
                    }
                    let open = self.array_open(id);
                    let close = self.right_brace(id);
                    for at in open.into_iter().chain(close) {
                        skip.push((at, at + 1));
                    }
                    true
                }
                Data::SwitchExpression { selector, .. } => {
                    let open = self.file.next(self.end(*selector));
                    let open = open.map(|open| open.start);
                    let close = self.right_brace(id);
                    skip.extend(open.into_iter().chain(close).map(|at| (at, at + 1)));
                    true
                }
                Data::Case { body, .. } => {
                    let to = body.map_or(node.end, |body| self.start(body));
                    skip.push((node.start, to));
                    body.is_some()
                }
                _ => true,
            }
        });
        merged(skip)
    }

    pub fn new_start(&self, id: Id) -> u32 {
        match self.file.data(id) {
            Data::NewClass {
                enclosing: Some(enclosing),
                ..
            } => self
                .file
                .next(self.end(*enclosing))
                .and_then(|dot| self.file.next(dot.end))
                .map_or(self.start(id), |token| token.start),
            _ => self.start(id),
        }
    }

    fn array_open(&self, id: Id) -> Option<u32> {
        let node = &self.file.ast[id];
        let Data::NewArray { ty, .. } = &node.data else {
            return None;
        };
        let from = ty.map_or(node.start, |ty| self.end(ty));
        self.token_in(from, node.end, TokenKind::LeftBrace)
    }

    fn handled(&self, root: Id) -> Vec<(u32, u32)> {
        let mut skip = Vec::new();
        self.visit(root, |id| {
            let node = &self.file.ast[id];
            match &node.data {
                Data::MethodInvocation { .. }
                | Data::ArrayAccess { .. }
                | Data::NewArray { .. }
                | Data::Lambda { .. }
                | Data::SwitchExpression { .. } => {
                    skip.push((node.start, node.end));
                    false
                }
                Data::NewClass { .. } => {
                    skip.push((self.new_start(id), node.end));
                    true
                }
                _ => true,
            }
        });
        merged(skip)
    }

    pub fn operands(&mut self, expr: Id, level: i32) {
        let start = self.start(expr);
        let first = self.handled(expr).first().copied();
        let sign = first
            .filter(|(from, _)| *from == start)
            .and_then(|(_, to)| self.file.next(to))
            .filter(|token| token.start < self.end(expr))
            .map(|token| token.start);
        if let Some(sign) = sign {
            self.at_least(sign, level);
        }
        self.nominal_except(Some(start), sign, expr, level + self.by.wrap, Some(level));
    }

    pub fn nominal(&mut self, expr: Id, level: i32) {
        self.nominal_after(None, expr, level);
    }

    pub fn nominal_after(&mut self, owner: Option<u32>, expr: Id, level: i32) {
        self.nominal_except(owner, None, expr, level, Some(level - self.by.wrap));
    }

    fn nominal_except(
        &mut self,
        owner: Option<u32>,
        sign: Option<u32>,
        expr: Id,
        level: i32,
        quotes: Option<i32>,
    ) {
        let start = self.start(expr);
        let end = self.end(expr);
        let skip = self.handled(expr);
        if owner != Some(start) && !is_skipped(&skip, start) {
            self.at_least(start, level);
        }
        if let Data::MethodInvocation { .. } | Data::ArrayAccess { .. } = self.file.data(expr) {
            let open = mark(self.file, expr);
            if self.is_first(open) {
                self.at_least(open, level);
            }
        }
        let is_assigned = matches!(
            self.file.data(expr),
            Data::Assignment { value, .. }
                if matches!(self.file.data(*value), Data::MemberReference { .. })
        );
        let quotes = quotes.map(Levels::one);
        let is_closing = |known: &Self, token: &Token| {
            quotes
                .as_ref()
                .is_some_and(|quotes| known.closes_at(token, quotes))
        };
        for token in self.first_tokens(start, end) {
            let is_kept = is_skipped(&skip, token.start) || is_closing(self, &token);
            if !is_kept && Some(token.start) != sign {
                let is_new = !is_assigned && self.is_reference_to_new(&token);
                let back = i32::from(is_new) * self.by.wrap;
                self.at_least(token.start, level - back);
            }
        }
    }

    fn call_name(&self, select: Id) -> u32 {
        self.file
            .previous(self.end(select))
            .map_or(self.start(select), |token| token.start)
    }

    fn call_parent(&self, select: Id, end: u32, levels: &Levels) -> Parent {
        let name = self.call_name(select);
        let column = self.line_column(name);
        let extra = self
            .file
            .previous(end)
            .filter(|close| self.is_first(close.start) && !self.is_tabbed(close.start))
            .map(|_| levels.plus(self.by.wrap));
        let add = |levels: Levels| match &extra {
            Some(extra) => levels.union(extra),
            None => levels,
        };
        let levels = add(Levels::one(column + self.by.basic).with(column + self.by.wrap));
        let same = add(Levels::one(column));
        Parent {
            line: self.line(name),
            call: same.clone(),
            same,
            lambda: levels.clone(),
            levels,
            extra,
            is_call: true,
        }
    }

    pub fn return_call(&mut self, start: u32, expr: Id) {
        if let Data::MethodInvocation { select, args, .. } = self.file.data(expr)
            && let Data::Identifier { .. } = self.file.data(*select)
        {
            let level = self.line_column(start) + self.by.basic;
            for arg in args {
                if !self.is_handled(*arg) {
                    self.at_least(self.start(*arg), level);
                }
            }
        }
    }

    pub fn expression_statement(&mut self, expr: Id, levels: &Levels) {
        let start = self.start(expr);
        let own = self.parent(start, levels);
        match self.file.data(expr) {
            Data::MethodInvocation { select, args, .. } => {
                self.call_statement(expr, *select, args, levels);
                self.nested(expr, &own, Place::Plain);
            }
            _ => {
                self.nominal_after(Some(start), expr, levels.min() + self.by.wrap);
                self.nested(expr, &own, Place::Plain);
            }
        }
    }

    pub fn is_handled(&self, id: Id) -> bool {
        matches!(
            self.file.data(id),
            Data::NewClass { .. }
                | Data::NewArray { .. }
                | Data::Lambda { .. }
                | Data::SwitchExpression { .. }
        )
    }

    fn is_constructor_call(&self, select: Id) -> bool {
        self.file.next(self.start(select)).is_some_and(|token| {
            token.end == self.end(select)
                && matches!(
                    token.kind,
                    TokenKind::Keyword(Keyword::Super | Keyword::This)
                )
        })
    }

    fn call_statement(&mut self, expr: Id, select: Id, args: &[Id], levels: &Levels) {
        let start = self.start(expr);
        let end = self.end(expr);
        let close = self.file.previous(end).map_or(end, |token| token.start);
        let name = self.call_name(select);
        let receiver = match self.file.data(select) {
            Data::MemberSelect { expr, .. } => Some(*expr),
            _ => None,
        };
        let (second, rooted) = receiver.map_or((None, None), |id| self.chain(select, id));
        let base = self.line_column(start);
        let step = match rooted.map(|id| self.file.data(id)) {
            None => 0,
            Some(Data::NewClass { .. } | Data::NewArray { .. }) => self.by.wrap,
            Some(_) => self.by.basic,
        };
        let open = self
            .file
            .next(self.end(select))
            .map_or(close, |token| token.start);
        let is_constructor = self.is_constructor_call(select);
        let is_split = self.is_first(open);
        let is_rooted = rooted.is_some_and(|root| {
            let after = self.next_token(self.end(root));
            self.column(after) != base
        });
        let moves = is_rooted || is_constructor && !is_split || !self.is_first(start);
        let levels = &if moves {
            Levels::one(base)
        } else {
            levels.plus(step)
        };
        let dot = self.call_dot(select);
        let moved = second.is_some_and(|select| {
            [
                self.call_dot(select),
                self.call_name(select),
                self.next_token(self.end(select)),
            ]
            .iter()
            .any(|at| self.is_first(*at))
        });
        let own = if moved {
            levels.plus(self.by.wrap)
        } else {
            levels.clone()
        };
        self.at_least(dot, own.min());
        self.at_least(name, own.min());
        if let Some(receiver) = receiver.filter(|_| second.is_none() && rooted.is_none()) {
            for token in self.first_tokens(self.after_paren(receiver), self.end(receiver)) {
                self.at_least(token.start, own.min());
            }
        }
        let is_qualified = receiver.is_some()
            && self.file.previous(self.end(select)).map(|token| token.kind)
                == Some(TokenKind::Keyword(Keyword::Super));
        if is_qualified {
            self.at_least(open, base + self.by.wrap);
        } else {
            self.exact_first(open, &own);
        }
        let is_split = is_split && !is_constructor;
        if is_split {
            self.at_least(open, levels.min() + self.by.wrap);
        }
        if self.line(open) == self.line(close) {
            return;
        }
        if args.is_empty() {
            self.at_least(close, base + self.by.wrap);
        }
        let skip = self.exclusions(expr);
        self.wrapped(start, close, &skip, self.by.wrap);
        for arg in args {
            if self.is_handled(*arg) {
                self.at_least(mark(self.file, *arg), own.min() + self.by.basic);
            } else {
                self.nominal_except(None, None, *arg, own.min() + self.by.basic, None);
            }
        }
        if is_constructor || is_qualified {
            self.aligned(close, &Levels::one(base));
        }
        if is_qualified {
            self.exact_first(close, &own.with(self.column(dot)));
            return;
        }
        let allowed = match receiver.and_then(|id| self.last_call(id)) {
            Some(before) => own.with(self.line_column(before)),
            None => own,
        };
        self.close_paren(open, close, &allowed);
    }

    fn last_call(&self, receiver: Id) -> Option<u32> {
        let mut id = receiver;
        loop {
            id = match self.file.data(id) {
                Data::MethodInvocation { select, .. } => return Some(self.call_name(*select)),
                Data::MemberSelect { expr, .. } => *expr,
                _ => return None,
            }
        }
    }

    fn call_dot(&self, select: Id) -> u32 {
        match self.file.data(select) {
            Data::MemberSelect { expr, .. } => self
                .file
                .next(self.end(*expr))
                .map_or(self.start(select), |token| token.start),
            _ => self.call_name(select),
        }
    }

    fn chain(&self, last: Id, receiver: Id) -> (Option<Id>, Option<Id>) {
        let mut id = receiver;
        let mut latest = last;
        let mut second = None;
        loop {
            id = match self.file.data(id) {
                Data::MethodInvocation { select, .. } => {
                    second = Some(latest);
                    latest = *select;
                    *select
                }
                Data::MemberSelect { expr, .. } => *expr,
                Data::ArrayAccess { .. }
                | Data::NewClass {
                    enclosing: None, ..
                }
                | Data::NewArray { .. }
                | Data::SwitchExpression { .. } => return (second, Some(id)),
                _ => return (second, None),
            }
        }
    }

    pub fn nested(&mut self, root: Id, parent: &Rc<Parent>, place: Place) {
        let mut pending = vec![(root, Rc::clone(parent), place)];
        while let Some((id, parent, place)) = pending.pop() {
            let data = self.file.data(id);
            match data {
                Data::MethodInvocation { .. } => {
                    self.call_chain(id, &parent, place, &mut pending);
                }
                Data::NewClass { .. }
                | Data::NewArray { .. }
                | Data::Lambda { .. }
                | Data::SwitchExpression { .. } => {
                    let step =
                        place.step(matches!(data, Data::SwitchExpression { .. }), self.by.wrap);
                    let parent = if step == 0 {
                        parent
                    } else {
                        Rc::new(parent.shifted(step))
                    };
                    self.tasks.push(Task::Nested(id, parent));
                }
                Data::ArrayAccess { .. } => {
                    let parent = Rc::new(Parent {
                        levels: parent.levels.plus(self.by.basic),
                        call: parent.call.plus(self.by.basic),
                        same: parent.same.plus(self.by.basic),
                        ..parent.as_ref().clone()
                    });
                    place.children(data, |child, place| {
                        pending.push((child, Rc::clone(&parent), place));
                    });
                }
                Data::MemberSelect { expr, .. }
                    if matches!(
                        self.file.data(self.unwrapped(*expr)),
                        Data::Conditional { .. }
                    ) =>
                {
                    pending.push((*expr, parent, Place::Plain));
                }
                _ => place.children(data, |child, place| {
                    pending.push((child, Rc::clone(&parent), place));
                }),
            }
        }
    }

    fn call_chain(
        &self,
        root: Id,
        parent: &Rc<Parent>,
        place: Place,
        pending: &mut Vec<(Id, Rc<Parent>, Place)>,
    ) {
        let mut links = Vec::new();
        let mut id = root;
        loop {
            id = match self.file.data(id) {
                Data::MethodInvocation { select, args, .. } => {
                    links.push((id, *select, args));
                    *select
                }
                Data::MemberSelect { expr, .. } => *expr,
                _ => break,
            }
        }
        let (outer, place) = match (self.file.data(id), links.last()) {
            (Data::Parenthesized { .. }, Some((_, select, _))) => {
                let at = self.call_name(*select);
                let levels = Levels::one(self.line_column(at));
                let place = if self.is_handled(self.unwrapped(id)) {
                    place
                } else {
                    Place::Plain
                };
                let parent = Parent {
                    lambda: levels.clone(),
                    is_call: true,
                    ..self.parent(at, &levels).as_ref().clone()
                };
                (Rc::new(parent), place)
            }
            _ => (Rc::clone(parent), place),
        };
        let inside = is_skipped(&self.arguments, self.start(root));
        let mut before: Option<Rc<Parent>> = None;
        for (call, select, args) in links.into_iter().rev() {
            let name = self.line(self.call_name(select));
            let levels = match &before {
                Some(before) if inside && name != before.line => before.levels.clone(),
                Some(before) => before.same.clone(),
                None => self.receiver_levels(id, select, parent, place),
            };
            let here = Rc::new(self.call_parent(select, self.end(call), &levels));
            for arg in args {
                pending.push((*arg, Rc::clone(&here), Place::Plain));
            }
            before = Some(here);
        }
        pending.push((id, outer, place.receiver()));
    }

    fn after_paren(&self, receiver: Id) -> u32 {
        let mut id = receiver;
        while let Data::MemberSelect { expr, .. } = self.file.data(id) {
            id = *expr;
        }
        match self.file.data(id) {
            Data::Parenthesized { .. } => self.end(id),
            _ => self.start(id),
        }
    }

    fn unwrapped(&self, id: Id) -> Id {
        let mut id = id;
        while let Data::Parenthesized { expr } = self.file.data(id) {
            id = *expr;
        }
        id
    }

    pub fn is_called(&self, id: Id) -> bool {
        let after = |at: u32, kind: TokenKind| {
            self.file
                .next(at)
                .filter(|token| token.kind == kind)
                .map(|token| token.end)
        };
        after(self.end(id), TokenKind::RightParen)
            .and_then(|at| after(at, TokenKind::Dot))
            .is_some()
    }

    fn receiver_levels(&self, root: Id, select: Id, parent: &Parent, place: Place) -> Levels {
        let pick = |line: usize| {
            if line == parent.line || !parent.is_call {
                parent.call.clone()
            } else {
                parent.levels.clone()
            }
        };
        match self.file.data(root) {
            Data::NewClass { .. } | Data::NewArray { .. } => {
                let start = self.new_start(root);
                let parent = parent.shifted(place.receiver().step(false, self.by.wrap));
                self.placed(start, &parent).plus(self.by.wrap)
            }
            Data::ArrayAccess { .. } | Data::SwitchExpression { .. } => {
                pick(self.line(self.start(root))).plus(self.by.basic)
            }
            _ => pick(self.line(self.call_name(select))),
        }
    }

    fn placed(&self, at: u32, parent: &Parent) -> Levels {
        if self.is_first(at) {
            return parent.levels.clone();
        }
        Levels::one(self.line_column(at))
    }

    pub fn nested_node(&mut self, id: Id, parent: &Rc<Parent>) {
        match self.file.data(id) {
            Data::NewClass { .. } => self.new_class(id, parent),
            Data::NewArray { .. } => self.new_array(id, parent),
            Data::Lambda { body, .. } => self.lambda(id, *body, parent),
            Data::SwitchExpression { selector, cases } => {
                let start = self.start(id);
                let is_inside = !self.is_first(start) && !parent.is_call;
                let levels = if self.line(start) == parent.line || is_inside {
                    parent.same.clone()
                } else {
                    parent.levels.clone()
                };
                self.exact_first(start, &levels);
                let cases = cases.clone();
                self.switch(id, *selector, &cases, &levels);
            }
            _ => {}
        }
    }

    fn new_class(&mut self, id: Id, parent: &Rc<Parent>) {
        let Data::NewClass {
            enclosing,
            args,
            body,
            ty,
            ..
        } = self.file.data(id)
        else {
            return;
        };
        let start = self.new_start(id);
        let levels = self.placed(start, parent);
        self.aligned(start, &levels);
        if let Some(enclosing) = enclosing {
            self.nested(*enclosing, parent, Place::Plain);
        }
        self.at_least(self.start(*ty), levels.min());
        let to = match self.file.data(*ty) {
            Data::ParameterizedType { ty, .. } => {
                let qualified = matches!(self.file.data(*ty), Data::MemberSelect { .. });
                if qualified {
                    self.file
                        .next(self.end(*ty))
                        .map_or(self.end(*ty), |token| token.end)
                } else {
                    self.end(*ty)
                }
            }
            _ => self.end(*ty),
        };
        for token in self.first_tokens(self.start(*ty), to) {
            self.at_least(token.start, levels.min());
        }
        self.exact_first(self.next_token(self.end(*ty)), &levels);
        let inner = self.parent(start, &levels.plus(self.by.wrap));
        if let Some(first) = args.first()
            && !matches!(
                self.file.data(*first),
                Data::NewClass { .. } | Data::NewArray { .. }
            )
            && self.is_first(mark(self.file, *first))
        {
            for arg in args {
                let comma = self.file.next(self.end(*arg));
                if let Some(comma) = comma.filter(|token| token.kind == TokenKind::Comma) {
                    self.at_least(comma.start, levels.min() + self.by.wrap);
                }
                self.nominal_except(None, None, *arg, levels.min() + self.by.wrap, None);
                if let Data::Lambda { .. } = self.file.data(*arg)
                    && (arg == first || self.is_first(self.start(*arg)))
                {
                    self.at_least(mark(self.file, *arg), levels.min() + self.by.wrap);
                }
            }
        }
        for arg in args {
            self.nested(*arg, &inner, Place::Plain);
        }
        if let Some(body) = body
            && let Data::Class(class) = self.file.data(*body)
            && let Some(open) = self.left_brace(*body)
        {
            let close = self.right_brace(*body);
            let mut all = levels.clone().union(&levels.plus(self.by.basic));
            if self.is_first(open) || close.is_none_or(|close| self.is_first(close)) {
                all = all.with(levels.min() + self.by.wrap);
            }
            let inner = if self.is_first(open) {
                self.braces(open, close, &all)
            } else {
                if let Some(close) = close {
                    self.exact_first(close, &all);
                }
                all.plus(self.by.basic)
            };
            self.members(&class.members, &inner);
        }
    }

    fn lambda(&mut self, id: Id, body: Id, parent: &Parent) {
        let start = self.start(id);
        let column = self.line_column(start);
        let constant = self.constant_around(start);
        let levels = if parent.is_call {
            if self.line(start) == parent.line {
                let own = Levels::one(column);
                match &parent.extra {
                    Some(extra) => own.union(extra),
                    None => own,
                }
            } else {
                parent.lambda.clone()
            }
        } else if let Some(constant) = constant {
            Levels::one(self.line_column(constant) + self.by.wrap)
        } else {
            let step = if self.is_first(start) {
                self.by.wrap
            } else {
                0
            };
            let owner = self.owner_mark(id);
            let head = owner.map_or(self.head_column(parent.line), |at| self.line_column(at));
            Levels::one(head + step)
        };
        let wrapped = levels.plus(self.by.wrap);
        let mut fits = self.aligned(start, &levels);
        let arrow = self
            .file
            .previous(self.start(body))
            .filter(|token| token.kind == TokenKind::Arrow);
        if let Some(arrow) = arrow {
            fits &= self.aligned(arrow.start, &wrapped);
        }
        let levels = match arrow {
            Some(arrow) if fits => levels.with(column).with(self.line_column(arrow.start)),
            _ => levels,
        };
        if let Data::Block { .. } = self.file.data(body) {
            self.braced_block(body, &levels);
        } else {
            self.returned_body(id, body, &wrapped);
            let step = if fits { self.by.wrap } else { 0 };
            let inner = Rc::new(Parent {
                same: levels.clone(),
                ..self.parent(start, &levels.plus(step)).as_ref().clone()
            });
            self.nested(body, &inner, Place::Plain);
        }
    }

    fn owner_mark(&self, id: Id) -> Option<u32> {
        let mut id = self.file.parent(id)?;
        while let Data::Parenthesized { .. } = self.file.data(id) {
            id = self.file.parent(id)?;
        }
        match self.file.data(id) {
            Data::Variable(variable) => {
                let assign = self.file.previous(self.start(variable.init?));
                assign.map(|token| token.start)
            }
            Data::NewArray { .. } => self.array_open(id),
            Data::NewClass { .. } => Some(self.new_start(id)),
            Data::Binary { .. }
            | Data::Conditional { .. }
            | Data::Assignment { .. }
            | Data::CompoundAssignment { .. }
            | Data::TypeCast { .. }
            | Data::Lambda { .. } => Some(mark(self.file, id)),
            _ => None,
        }
    }

    fn returned_body(&mut self, id: Id, body: Id, wrapped: &Levels) {
        let owner = self.file.parent(id).map(|owner| self.file.data(owner));
        let sign = self.line(mark(self.file, body));
        if !matches!(owner, Some(Data::Return { .. })) || sign == self.line(mark(self.file, id)) {
            return;
        }
        let at = self.start(body);
        let first = self.file.next(at).map(|token| token.kind);
        if first == Some(TokenKind::Keyword(Keyword::New)) {
            return;
        }
        if !self.fits(self.column(at), wrapped) {
            self.report(at, &wrapped.describe());
        }
    }

    fn new_array(&mut self, id: Id, parent: &Rc<Parent>) {
        let node = &self.file.ast[id];
        let Data::NewArray {
            ty,
            dimensions,
            initializers,
            ..
        } = &node.data
        else {
            return;
        };
        let start = node.start;
        if !dimensions.is_empty() {
            let inner = Rc::new(Parent {
                same: parent.same.plus(self.by.wrap),
                ..parent.shifted(self.by.wrap)
            });
            for dimension in dimensions {
                self.nested(*dimension, &inner, Place::Plain);
            }
        }
        if let Some(ty) = ty {
            self.aligned(start, &parent.levels);
            self.at_least(self.start(*ty), self.line_column(start));
        }
        let (Some(items), Some(open)) = (initializers, self.array_open(id)) else {
            return;
        };
        let line = self.line_column(if ty.is_some() { start } else { open });
        let is_moved =
            self.is_first(open) || self.is_in_annotation(id) && self.follows_first_sign(open);
        let levels = if ty.is_some() || !is_moved {
            Levels::one(line)
        } else {
            Levels::one(parent.lambda.min() - self.by.wrap)
        };
        self.array_body(id, items, open, &levels);
    }

    fn first_inside(&self, open: u32) -> Option<i32> {
        let index = self.file.line_index(open);
        let line = self.file.line_text(index);
        let split = open as usize + 1 - self.file.line_start(index);
        let (before, after) = line.split_at_checked(split)?;
        let from = usize::try_from(self.column(open) + 1).ok()?;
        let known = if self.file.is_plain(index) {
            split
        } else {
            before.encode_utf16().count()
        };
        let widened = from.saturating_sub(known);
        let mut units = after.encode_utf16().skip(widened);
        let is_blank = |unit: &u16| {
            char::from_u32(u32::from(*unit)).is_some_and(|c| c.is_whitespace() && c != '\u{a0}')
        };
        let mut first = from;
        loop {
            match units.next() {
                Some(unit) if is_blank(&unit) => first += 1,
                Some(_) => break,
                None if known + after.encode_utf16().count() == first => return None,
                None => break,
            }
        }
        Some(i32::try_from(first).unwrap_or(i32::MAX))
    }

    fn follows_first_sign(&self, open: u32) -> bool {
        self.file.previous(open).is_some_and(|token| {
            matches!(token.kind, TokenKind::LeftParen | TokenKind::Assign)
                && self.is_first(token.start)
        })
    }

    fn is_in_annotation(&self, id: Id) -> bool {
        self.file
            .ancestors(id)
            .take(2)
            .any(|id| matches!(self.file.data(id), Data::Annotation { .. }))
    }

    fn array_body(&mut self, id: Id, items: &[Id], open: u32, levels: &Levels) {
        let mut pending = vec![(id, items.to_vec(), open, levels.clone(), true)];
        while let Some((id, items, open, levels, outer)) = pending.pop() {
            let brace = if outer && self.is_first(open) {
                levels.plus(self.by.brace)
            } else {
                levels.clone()
            };
            let wrapped = brace.max() + self.by.wrap;
            let brace = brace.with(wrapped);
            self.exact_first(open, &brace);
            if let Some(close) = self.right_brace(id) {
                self.exact_first(close, &brace);
            }
            let mut inner = levels.plus(self.by.array).union(&levels.plus(self.by.wrap));
            if let Some(first) = self.first_inside(open).filter(|_| !items.is_empty()) {
                inner = inner.with(first).with(self.column(open) + self.by.wrap);
            }
            if outer && self.is_first(open) && self.is_in_annotation(id) {
                inner = inner.with(self.column(open) + self.by.wrap);
            }
            let parent = self.parent(open, &inner);
            for item in items {
                if let Data::NewArray {
                    ty: None,
                    initializers: Some(items),
                    ..
                } = self.file.data(item)
                    && let Some(open) = self.array_open(item)
                {
                    pending.push((item, items.clone(), open, inner.clone(), false));
                    continue;
                }
                let start = self.start(item);
                let handled = self.handled(item);
                let is_new = matches!(
                    self.file.data(item),
                    Data::NewClass { .. } | Data::NewArray { .. } | Data::SwitchExpression { .. }
                );
                let end = self.end(item);
                let first = if is_new {
                    start
                } else {
                    self.file
                        .tokens(start, end)
                        .iter()
                        .map(|token| token.start)
                        .find(|at| !is_skipped(&handled, *at))
                        .unwrap_or(end)
                };
                if first < end {
                    self.exact_first(first, &inner);
                }
                let (skip, wrap) = if let Data::Annotation { .. } = self.file.data(item) {
                    (self.array_ranges(item), 0)
                } else {
                    (handled, self.by.wrap)
                };
                for token in self.first_tokens(start, end) {
                    let is_kept = is_skipped(&skip, token.start) || self.closes_at(&token, &inner);
                    if token.start != first && !is_kept {
                        self.at_least(token.start, inner.min() + wrap);
                    }
                }
                self.nested(item, &parent, Place::Plain);
            }
        }
    }
}

pub fn mark(file: &File<'_>, id: Id) -> u32 {
    let start = |id: Id| file.ast[id].start;
    let after = |id: Id| {
        file.next(file.ast[id].end)
            .map_or(start(id), |token| token.start)
    };
    match file.data(id) {
        Data::Binary { left, .. } => after(*left),
        Data::Assignment { target, .. } | Data::CompoundAssignment { target, .. } => after(*target),
        Data::Conditional { condition, .. } => after(*condition),
        Data::Unary { expr, .. } if start(*expr) == start(id) => after(*expr),
        Data::MemberSelect { expr, .. }
        | Data::MemberReference { expr, .. }
        | Data::InstanceOf { expr, .. }
        | Data::ArrayAccess { expr, .. } => after(*expr),
        Data::MethodInvocation { select, .. } => after(*select),
        Data::Lambda { body, .. } => file
            .previous(start(*body))
            .map_or(start(id), |arrow| arrow.start),
        _ => start(id),
    }
}
