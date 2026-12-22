use super::checker::{Checker, Parent, Task, is_skipped, merged};
use super::levels::{Levels, STEP, WRAP};
use crate::ast::{Data, Id};
use crate::token::{Keyword, TokenKind};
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
                Data::NewClass { .. } | Data::Block { .. } => {
                    skip.push((self.new_start(id), node.end));
                    matches!(node.data, Data::NewClass { .. })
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
                Data::SwitchExpression { .. } => {
                    skip.extend(self.right_brace(id).map(|at| (at, at + 1)));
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

    pub fn nominal(&mut self, expr: Id, level: i32) {
        self.nominal_after(None, expr, level);
    }

    pub fn nominal_after(&mut self, owner: Option<u32>, expr: Id, level: i32) {
        let start = self.start(expr);
        let end = self.end(expr);
        let skip = self.handled(expr);
        if owner != Some(start) && !is_skipped(&skip, start) {
            self.at_least(start, level);
        }
        for token in self.first_tokens(start, end) {
            if !is_skipped(&skip, token.start) {
                self.at_least(token.start, level);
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
            .filter(|close| self.is_first(close.start))
            .map(|_| levels.plus(WRAP));
        let add = |levels: Levels| match &extra {
            Some(extra) => levels.union(extra),
            None => levels,
        };
        let levels = add(Levels::one(column + STEP).with(column + WRAP));
        let same = add(Levels::one(column));
        Parent {
            line: self.line(name),
            call: same.clone(),
            same,
            direct: levels.clone(),
            lambda: levels.clone(),
            levels,
            extra,
            is_call: true,
        }
    }

    pub fn return_call(&mut self, expr: Id) {
        if let Data::MethodInvocation { select, args, .. } = self.file.data(expr)
            && let Data::Identifier { .. } = self.file.data(*select)
        {
            let level = self.line_column(self.start(expr)) + STEP;
            for arg in args {
                self.nominal(*arg, level);
            }
        }
    }

    pub fn expression_statement(&mut self, expr: Id, levels: &Levels) {
        let start = self.start(expr);
        let step = match self.file.data(expr) {
            Data::Assignment { .. } => WRAP,
            _ => 0,
        };
        let own = self.parent(start, levels, step);
        match self.file.data(expr) {
            Data::MethodInvocation { select, args, .. } => {
                self.call_statement(expr, *select, args, levels);
                self.nested(expr, &own);
            }
            _ => {
                self.nominal_after(Some(start), expr, levels.min() + WRAP);
                self.nested(expr, &own);
            }
        }
    }

    fn is_handled(&self, id: Id) -> bool {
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
        let (chained, rooted) = receiver.map_or((false, None), |id| self.chain(id));
        let direct = rooted.is_some() && rooted == receiver;
        let base = self.line_column(start);
        let levels = &if rooted.is_some() || self.is_constructor_call(select) {
            Levels::one(base)
        } else {
            levels.clone()
        };
        let dot = receiver
            .and_then(|id| self.file.next(self.end(id)))
            .map_or(name, |token| token.start);
        let moved = chained && (self.is_first(dot) || self.is_first(name));
        let own = if moved {
            levels.plus(WRAP)
        } else {
            levels.clone()
        };
        let shift = i32::from(direct && base < WRAP + WRAP);
        self.at_least(dot, own.min() + shift);
        self.at_least(name, own.min());
        let open = self
            .file
            .next(self.end(select))
            .map_or(close, |token| token.start);
        if args.is_empty() || self.line(open) == self.line(close) {
            return;
        }
        let skip = self.exclusions(expr);
        self.wrapped(start, close, &skip, WRAP);
        for arg in args {
            if self.is_handled(*arg) {
                self.at_least(self.start(*arg), own.min() + STEP);
            } else {
                self.nominal(*arg, own.min() + STEP);
            }
        }
        let allowed = if chained { own.with(base) } else { own };
        self.close_paren(open, close, &allowed);
    }

    fn chain(&self, receiver: Id) -> (bool, Option<Id>) {
        let mut id = receiver;
        let mut chained = false;
        loop {
            id = match self.file.data(id) {
                Data::MethodInvocation { select, .. } => {
                    chained = true;
                    *select
                }
                Data::MemberSelect { expr, .. } => *expr,
                Data::ArrayAccess { .. }
                | Data::NewClass { .. }
                | Data::NewArray { .. }
                | Data::SwitchExpression { .. } => return (chained, Some(id)),
                _ => return (chained, None),
            }
        }
    }

    pub fn nested(&mut self, root: Id, parent: &Rc<Parent>) {
        let direct = if parent.direct == parent.levels {
            Rc::clone(parent)
        } else {
            Rc::new(Parent {
                levels: parent.direct.clone(),
                ..parent.as_ref().clone()
            })
        };
        let mut pending = vec![(root, Rc::clone(parent), true)];
        while let Some((id, parent, is_direct)) = pending.pop() {
            match self.file.data(id) {
                Data::MethodInvocation { .. } => self.call_chain(id, &parent, &mut pending),
                Data::NewClass { .. }
                | Data::NewArray { .. }
                | Data::Lambda { .. }
                | Data::SwitchExpression { .. } => {
                    let parent = if is_direct {
                        Rc::clone(&direct)
                    } else {
                        parent
                    };
                    self.tasks.push(Task::Nested(id, parent));
                }
                data => {
                    let is_direct = is_direct
                        && matches!(
                            data,
                            Data::Conditional { .. }
                                | Data::Assignment { .. }
                                | Data::Parenthesized { .. }
                        );
                    data.children(&mut |child| {
                        pending.push((child, Rc::clone(&parent), is_direct));
                    });
                }
            }
        }
    }

    fn call_chain(&self, root: Id, parent: &Rc<Parent>, pending: &mut Vec<(Id, Rc<Parent>, bool)>) {
        let mut links = Vec::new();
        let mut id = root;
        let mut rooted = false;
        loop {
            id = match self.file.data(id) {
                Data::MethodInvocation { select, args, .. } => {
                    links.push((id, *select, args));
                    *select
                }
                Data::MemberSelect { expr, .. } => *expr,
                Data::ArrayAccess { .. }
                | Data::NewClass { .. }
                | Data::NewArray { .. }
                | Data::SwitchExpression { .. } => {
                    rooted = true;
                    break;
                }
                _ => break,
            }
        }
        pending.push((id, Rc::clone(parent), false));
        let start = self.start(root);
        let base = self.line_column(start);
        let constructor = matches!(
            self.file.data(root),
            Data::MethodInvocation { select, .. } if self.is_constructor_call(*select)
        );
        let levels = if rooted || constructor {
            Levels::one(base)
        } else if self.line(start) == parent.line {
            parent.call.clone()
        } else {
            parent.levels.clone()
        };
        let first = links.last().map(|link| link.0);
        for (id, select, args) in links {
            if args.is_empty() {
                continue;
            }
            let chained = first != Some(id);
            let mut own = levels.clone();
            if chained {
                let dot = match self.file.data(select) {
                    Data::MemberSelect { expr, .. } => self.file.next(self.end(*expr)),
                    _ => None,
                };
                let name = self.call_name(select);
                if self.is_first(name) || dot.is_some_and(|dot| self.is_first(dot.start)) {
                    own = own.plus(WRAP);
                }
                own = own.with(base);
            }
            let inner = Rc::new(self.call_parent(select, self.end(id), &own));
            for arg in args {
                pending.push((*arg, Rc::clone(&inner), false));
            }
        }
    }

    fn placed(&self, at: u32, parent: &Parent) -> Levels {
        if self.is_first(at) {
            return parent.levels.clone();
        }
        let own = Levels::one(self.line_column(at));
        match &parent.extra {
            Some(extra) if self.line(at) == parent.line => own.union(extra),
            _ => own,
        }
    }

    pub fn nested_node(&mut self, id: Id, parent: &Rc<Parent>) {
        match self.file.data(id) {
            Data::NewClass { .. } => self.new_class(id, parent),
            Data::NewArray { .. } => self.new_array(id, parent),
            Data::Lambda { body, .. } => self.lambda(id, *body, parent),
            Data::SwitchExpression { selector, cases } => {
                let start = self.start(id);
                let levels = if self.line(start) == parent.line {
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
        self.at_least(start, levels.min());
        if let Some(enclosing) = enclosing {
            self.nested(*enclosing, parent);
        }
        for token in self.first_tokens(self.start(*ty), self.end(*ty)) {
            self.at_least(token.start, levels.min());
        }
        let inner = self.parent(start, &levels.plus(WRAP), 0);
        if let Some(first) = args.first()
            && self.line(self.mark(*first)) != self.line(start)
        {
            for arg in args {
                self.nominal(*arg, levels.min() + WRAP);
            }
        }
        for arg in args {
            self.nested(*arg, &inner);
        }
        if let Some(body) = body
            && let Data::Class(class) = self.file.data(*body)
            && let Some(open) = self.left_brace(*body)
        {
            let wrapped = levels.min() + WRAP;
            let all = levels.clone().union(&levels.plus(STEP)).with(wrapped);
            let close = self.right_brace(*body);
            let inner = if self.is_first(open) {
                self.braces(open, close, &all)
            } else {
                if let Some(close) = close {
                    self.exact_first(close, &all);
                }
                all.plus(STEP)
            };
            self.members(&class.members, &inner);
        }
    }

    pub fn mark(&self, id: Id) -> u32 {
        let after = |id: Id| {
            self.file
                .next(self.end(id))
                .map_or(self.start(id), |token| token.start)
        };
        match self.file.data(id) {
            Data::Binary { left, .. } => after(*left),
            Data::Assignment { target, .. } | Data::CompoundAssignment { target, .. } => {
                after(*target)
            }
            Data::Conditional { condition, .. } => after(*condition),
            Data::Unary { expr, .. } if self.start(*expr) == self.start(id) => after(*expr),
            Data::MemberSelect { expr, .. }
            | Data::MemberReference { expr, .. }
            | Data::InstanceOf { expr, .. }
            | Data::ArrayAccess { expr, .. } => after(*expr),
            Data::MethodInvocation { select, .. } => after(*select),
            Data::Lambda { params, .. } => {
                params.last().map_or(self.start(id), |last| after(*last))
            }
            _ => self.start(id),
        }
    }

    fn lambda(&mut self, id: Id, body: Id, parent: &Parent) {
        let start = self.start(id);
        let column = self.line_column(start);
        let levels = if self.line(start) == parent.line {
            let own = Levels::one(column);
            match &parent.extra {
                Some(extra) => own.union(extra),
                None => own,
            }
        } else if !self.is_first(start) && !parent.is_call {
            Levels::one(column)
        } else if !self.is_first(start) || column >= parent.lambda.min() {
            parent.lambda.clone().with(column)
        } else {
            parent.lambda.clone()
        };
        self.at_least(start, levels.min());
        let arrow = self
            .file
            .previous(self.start(body))
            .filter(|token| token.kind == TokenKind::Arrow);
        if let Some(arrow) = arrow {
            self.at_least(arrow.start, levels.min() + WRAP);
        }
        if let Data::Block { .. } = self.file.data(body) {
            let open = self.start(body);
            let close = self.right_brace(body);
            _ = (open, close);
            self.braced_block(body, &levels);
        } else {
            let inner = Rc::new(Parent {
                same: levels.clone(),
                ..self.parent(start, &levels.plus(WRAP), 0).as_ref().clone()
            });
            self.nested(body, &inner);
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
        for dimension in dimensions {
            self.nested(*dimension, parent);
        }
        if ty.is_some() {
            self.at_least(start, parent.levels.min());
        }
        let (Some(items), Some(open)) = (initializers, self.array_open(id)) else {
            return;
        };
        let line = self.line_column(if ty.is_some() { start } else { open });
        let levels = if ty.is_some() || !self.is_first(open) {
            Levels::one(line)
        } else {
            Levels::one(parent.lambda.min() - WRAP)
        };
        self.array_body(id, items, open, &levels);
    }

    fn array_body(&mut self, id: Id, items: &[Id], open: u32, levels: &Levels) {
        let mut pending = vec![(id, items.to_vec(), open, levels.clone(), true)];
        while let Some((id, items, open, levels, outer)) = pending.pop() {
            let brace = if outer && self.is_first(open) {
                levels.plus(STEP)
            } else {
                levels.clone()
            };
            let wrapped = brace.max() + WRAP;
            let brace = brace.with(wrapped);
            self.exact_first(open, &brace);
            if let Some(close) = self.right_brace(id) {
                self.exact_first(close, &brace);
            }
            let mut inner = levels.plus(STEP).union(&levels.plus(WRAP));
            if let Some(first) = items.first()
                && self.line(self.start(*first)) == self.line(open)
            {
                let column = self.column(self.start(*first));
                inner = inner.with(column).with(self.column(open) + WRAP);
            }
            let parent = self.parent(open, &inner, 0);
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
                if !matches!(
                    self.file.data(item),
                    Data::MethodInvocation { .. } | Data::Lambda { .. } | Data::ArrayAccess { .. }
                ) {
                    self.exact_first(start, &inner);
                }
                let (skip, wrap) = if let Data::Annotation { .. } = self.file.data(item) {
                    (self.array_ranges(item), 0)
                } else {
                    (self.handled(item), WRAP)
                };
                for token in self.first_tokens(start, self.end(item)) {
                    if !is_skipped(&skip, token.start) {
                        self.at_least(token.start, inner.min() + wrap);
                    }
                }
                self.nested(item, &parent);
            }
        }
    }
}
