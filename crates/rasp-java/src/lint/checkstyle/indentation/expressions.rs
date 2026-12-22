use super::checker::{Checker, Parent, Task, is_skipped};
use super::levels::{Levels, STEP, WRAP};
use crate::ast::{Data, Id};
use crate::token::TokenKind;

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
                Data::NewArray {
                    initializers: Some(_),
                    ..
                } => {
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
        skip.sort_unstable();
        let mut merged: Vec<(u32, u32)> = Vec::with_capacity(skip.len());
        for (start, end) in skip {
            match merged.last_mut() {
                Some(last) if start < last.1 => last.1 = last.1.max(end),
                _ => merged.push((start, end)),
            }
        }
        merged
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
        skip.sort_unstable();
        let mut merged: Vec<(u32, u32)> = Vec::with_capacity(skip.len());
        for (start, end) in skip {
            match merged.last_mut() {
                Some(last) if start < last.1 => last.1 = last.1.max(end),
                _ => merged.push((start, end)),
            }
        }
        merged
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

    fn call_parent(&self, select: Id) -> Parent {
        let name = self.call_name(select);
        let column = self.line_column(name);
        let levels = Levels::one(column + STEP).with(column + WRAP);
        Parent {
            line: self.line(name),
            lambda: levels.clone(),
            levels,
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
        let own = Parent {
            line: self.line(start),
            levels: levels.clone(),
            lambda: Levels::one(self.line_column(start) + WRAP),
        };
        match self.file.data(expr) {
            Data::MethodInvocation { select, args, .. } => {
                self.call_statement(expr, *select, args, levels);
                self.nested(expr, &own);
            }
            _ => {
                self.nominal_after(Some(start), expr, levels.min() + WRAP);
                self.operands(expr, &own);
            }
        }
    }

    pub fn operands(&mut self, expr: Id, own: &Parent) {
        if let Data::Assignment { value, .. } = self.file.data(expr)
            && self.is_handled(*value)
        {
            let direct = Parent {
                levels: own.levels.plus(WRAP),
                ..own.clone()
            };
            self.nested(*value, &direct);
        } else {
            self.nested(expr, own);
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
        let levels = &if rooted.is_some() {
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
            self.nominal(*arg, own.min() + STEP);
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

    pub fn nested(&mut self, root: Id, parent: &Parent) {
        let mut pending = vec![(root, parent.clone())];
        while let Some((id, parent)) = pending.pop() {
            match self.file.data(id) {
                Data::MethodInvocation { select, args, .. } => {
                    if !args.is_empty() {
                        let inner = self.call_parent(*select);
                        for arg in args {
                            pending.push((*arg, inner.clone()));
                        }
                    }
                    pending.push((*select, parent));
                }
                Data::NewClass { .. }
                | Data::NewArray { .. }
                | Data::Lambda { .. }
                | Data::SwitchExpression { .. } => self.tasks.push(Task::Nested(id, parent)),
                data => data.children(&mut |child| pending.push((child, parent.clone()))),
            }
        }
    }

    fn placed(&self, at: u32, levels: &Levels) -> Levels {
        if self.is_first(at) {
            levels.clone()
        } else {
            Levels::one(self.line_column(at))
        }
    }

    pub fn nested_node(&mut self, id: Id, parent: &Parent) {
        match self.file.data(id) {
            Data::NewClass { .. } => self.new_class(id, parent),
            Data::NewArray { .. } => self.new_array(id, parent),
            Data::Lambda { body, .. } => self.lambda(id, *body, parent),
            Data::SwitchExpression { selector, cases } => {
                let start = self.start(id);
                let levels = if self.is_first(start) {
                    parent.levels.clone()
                } else {
                    Levels::one(self.line_column(start))
                };
                self.exact_first(start, &levels);
                let cases = cases.clone();
                self.switch(id, *selector, &cases, &levels);
            }
            _ => {}
        }
    }

    fn new_class(&mut self, id: Id, parent: &Parent) {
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
        let levels = self.placed(start, &parent.levels);
        self.at_least(start, levels.min());
        if let Some(enclosing) = enclosing {
            self.nested(*enclosing, parent);
        }
        for token in self.first_tokens(self.start(*ty), self.end(*ty)) {
            self.at_least(token.start, levels.min());
        }
        let inner = Parent {
            line: self.line(start),
            levels: levels.plus(WRAP),
            lambda: Levels::one(self.line_column(start) + WRAP),
        };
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

    fn mark(&self, id: Id) -> u32 {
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
            let inner = self.braces(open, close, &levels);
            self.block_children(body, open, close, &inner);
        } else {
            let inner = Parent {
                line: self.line(start),
                levels: levels.plus(WRAP),
                lambda: Levels::one(column + WRAP),
            };
            self.nested(body, &inner);
        }
    }

    fn new_array(&mut self, id: Id, parent: &Parent) {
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
            Levels::one(parent.levels.min())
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
            let parent = Parent {
                line: self.line(open),
                levels: inner.clone(),
                lambda: Levels::one(self.line_column(open) + WRAP),
            };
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
                let skip = self.handled(item);
                for token in self.first_tokens(start, self.end(item)) {
                    if !is_skipped(&skip, token.start) {
                        self.at_least(token.start, inner.min() + WRAP);
                    }
                }
                self.nested(item, &parent);
            }
        }
    }
}
