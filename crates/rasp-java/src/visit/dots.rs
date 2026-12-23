/*! Ported from google-java-format 2.0.0 (Copyright Google Inc.), Apache License 2.0, modified: rewritten in Rust. See LICENSE-google-java-format. */

use super::names::type_prefix_length;
use super::{Data, Id, Visitor, ZERO};
use crate::layout::{Break, BreakMode, Indent, Tag};

const LOG_METHODS: [&str; 16] = [
    "at",
    "atConfig",
    "atDebug",
    "atFine",
    "atFiner",
    "atFinest",
    "atInfo",
    "atMostEvery",
    "atSevere",
    "atWarning",
    "every",
    "log",
    "logVarargs",
    "perUnique",
    "withCause",
    "withStackTrace",
];

struct Indents {
    type_args: Indent,
    args: Indent,
    hugged: Indent,
}

impl<'a, 's> Visitor<'a, 's> {
    pub(super) fn array_base(&self, mut id: Id) -> Id {
        while let Data::ArrayAccess { expr, .. } = self.data(id) {
            id = *expr;
        }
        id
    }

    fn array_indices(&self, mut id: Id) -> Vec<Id> {
        let mut indices = Vec::new();
        while let Data::ArrayAccess { expr, index } = self.data(id) {
            indices.push(*index);
            id = *expr;
        }
        indices.reverse();
        indices
    }

    fn method_name(&self, id: Id) -> Option<&'s str> {
        let Data::MethodInvocation { select, .. } = self.data(id) else {
            return None;
        };
        match self.data(*select) {
            Data::MemberSelect { name, .. } | Data::Identifier { name } => Some(name),
            _ => None,
        }
    }

    fn method_receiver(&self, id: Id) -> Option<Id> {
        if let Data::MethodInvocation { select, .. } = self.data(id)
            && let Data::MemberSelect { expr, .. } = self.data(*select)
        {
            Some(*expr)
        } else {
            None
        }
    }

    pub(super) fn handle_log_statement(&mut self, id: Id) -> bool {
        if !matches!(self.method_name(id), Some("log" | "logVarargs")) {
            return false;
        }
        let mut parts = Vec::new();
        let mut at = Some(id);
        while let Some(id) = at
            && let Some(name) = self.method_name(id)
        {
            parts.push(id);
            if !LOG_METHODS.contains(&name) {
                return false;
            }
            at = self.method_receiver(id);
        }
        let Some(root) = at.filter(|id| matches!(self.data(*id), Data::Identifier { .. })) else {
            return false;
        };
        parts.push(root);
        parts.reverse();
        let last = parts.len() - 1;
        self.visit_dot_with_prefix(&parts, false, &[last], BreakMode::Fill);
        true
    }

    pub(super) fn visit_dot(&mut self, root: Id) {
        let mut items = Vec::new();
        let mut primary = None;
        let mut next = Some(root);
        while let Some(id) = next {
            let base = self.array_base(id);
            match self.data(base) {
                Data::MemberSelect { expr, .. } => next = Some(*expr),
                Data::MethodInvocation { .. } => next = self.method_receiver(base),
                Data::Identifier { .. } => next = None,
                _ => {
                    primary = Some(id);
                    break;
                }
            }
            items.push(id);
        }
        items.reverse();
        let mut need_dot = false;
        if let Some(primary) = primary {
            need_dot = self.visit_primary(primary, !items.is_empty());
            if items.is_empty() {
                self.builder.close();
                return;
            }
        }
        let mut prefixes: Vec<usize> = Vec::new();
        prefixes.extend(type_prefix_length(&self.simple_names(&items)));
        let is_invocation = |id: Id| matches!(self.data(id), Data::MethodInvocation { .. });
        let first_invocation = items.iter().position(|id| is_invocation(*id));
        let invocations = items
            .iter()
            .enumerate()
            .filter(|(at, id)| is_invocation(**id) && (*at > 0 || primary.is_some()))
            .count();
        if invocations == 1
            && let Some(first) = first_invocation.filter(|first| *first > 0)
            && !prefixes.contains(&first)
        {
            prefixes.push(first);
        }
        if prefixes.is_empty()
            && matches!(self.data(items[0]), Data::Identifier { name } if matches!(*name, "this" | "super"))
        {
            prefixes.push(1);
        }
        let mut mode = BreakMode::Fill;
        for (at, item) in items.iter().enumerate() {
            if matches!(
                self.method_name(*item),
                Some("stream" | "parallelStream" | "toBuilder")
            ) {
                mode = BreakMode::Unified;
                if !prefixes.contains(&at) {
                    prefixes.push(at);
                }
            }
        }
        if prefixes.is_empty() {
            self.visit_regular_dot(&items, need_dot);
        } else {
            self.visit_dot_with_prefix(&items, need_dot, &prefixes, mode);
        }
        if primary.is_some() {
            self.builder.close();
        }
    }

    fn visit_primary(&mut self, primary: Id, has_items: bool) -> bool {
        let base = self.array_base(primary);
        let anonymous = matches!(self.data(primary), Data::NewClass { body: Some(_), .. });
        if anonymous {
            self.builder.open(ZERO);
            self.scan(base);
            self.token(".");
        } else {
            self.builder.open(self.plus(4));
            if has_items {
                self.do_not_hug(primary);
            }
            self.scan(base);
            self.builder.break_op("");
        }
        self.format_array_indices(&self.array_indices(primary));
        !anonymous
    }

    fn visit_regular_dot(&mut self, items: &[Id], need_dot: bool) {
        let trailing = items.len() > 1;
        let continued = need_dot;
        let mut need_dot = need_dot;
        if !continued {
            self.builder.open(self.plus(4));
        }
        let min_length = self.multiplier * 4;
        let mut length = if continued { min_length } else { 0 };
        let mut has_broken = continued;
        for (at, item) in items.iter().enumerate() {
            let last = at + 1 == items.len();
            if need_dot {
                if length > min_length {
                    self.builder.break_op("");
                    has_broken = true;
                }
                self.token(".");
                length += 1;
            }
            if !has_broken && !last {
                self.do_not_hug(*item);
            }
            let first_indent = if trailing { ZERO } else { self.plus(-4) };
            if !self.fill_first_argument(*item, items, first_indent) {
                let tag = self.builder.new_tag();
                self.dot_expression_up_to_args(*item, tag);
                let four_if = |condition: bool| if condition { self.plus(4) } else { ZERO };
                let indents = Indents {
                    type_args: self.if_broken(tag, 4, 0),
                    args: four_if(trailing || need_dot),
                    hugged: four_if(!has_broken && !last),
                };
                self.dot_expression_args(*item, &indents);
            }
            if length <= min_length {
                length = length.saturating_add(self.length(*item));
            }
            need_dot = true;
        }
        if !continued {
            self.builder.close();
        }
    }

    const fn if_broken(&self, tag: Tag, then: i32, otherwise: i32) -> Indent {
        Indent::If {
            tag,
            then: then * self.multiplier,
            otherwise: otherwise * self.multiplier,
        }
    }

    fn fill_first_argument(&mut self, item: Id, items: &[Id], indent: Indent) -> bool {
        if items.len() < 2 {
            return false;
        }
        let Data::MethodInvocation {
            type_args,
            select,
            args,
        } = self.data(item)
        else {
            return false;
        };
        let (Data::Identifier { name }, [arg]) = (self.data(*select), args.as_slice()) else {
            return false;
        };
        if crate::text::width(name) > 4 || !type_args.is_empty() || self.is_lambda(*arg) {
            return false;
        }
        self.builder.open(ZERO);
        self.builder.open(indent);
        self.token(name);
        self.token("(");
        self.scan(*arg);
        self.builder.close();
        self.token(")");
        self.builder.close();
        true
    }

    fn visit_dot_with_prefix(
        &mut self,
        items: &[Id],
        need_dot: bool,
        prefixes: &[usize],
        prefix_mode: BreakMode,
    ) {
        let trailing = prefixes.last().is_some_and(|last| *last < items.len() - 1);
        self.builder.open(self.plus(4));
        for _ in prefixes {
            self.builder.open(ZERO);
        }
        let mut unconsumed = prefixes.to_vec();
        unconsumed.sort_unstable_by(|left, right| right.cmp(left));
        let continued = need_dot;
        let mut need_dot = need_dot;
        let name_tag = self.builder.new_tag();
        for (at, item) in items.iter().enumerate() {
            if !continued && (at == 0 || prefixes.contains(&at)) && at < items.len() - 1 {
                self.do_not_hug(*item);
            }
            if need_dot {
                let mode = if unconsumed.last().is_some_and(|prefix| at <= *prefix) {
                    prefix_mode
                } else {
                    BreakMode::Unified
                };
                self.builder.push_break(Break {
                    tag: Some(name_tag),
                    ..Break::new(mode, "", ZERO)
                });
                self.token(".");
            }
            let tag = self.builder.new_tag();
            self.dot_expression_up_to_args(*item, tag);
            if unconsumed.last() == Some(&at) {
                self.builder.close();
                unconsumed.pop();
            }
            let otherwise = if trailing { 4 } else { 0 };
            let indents = Indents {
                type_args: self.if_broken(tag, 4, 0),
                args: self.if_broken(name_tag, 4, otherwise),
                hugged: self.if_broken(name_tag, 0, otherwise),
            };
            self.dot_expression_args(*item, &indents);
            need_dot = true;
        }
        self.builder.close();
    }

    fn simple_names(&self, items: &[Id]) -> Vec<&'s str> {
        let mut names = Vec::new();
        for item in items {
            let base = self.array_base(*item);
            match self.data(base) {
                Data::MemberSelect { name, .. } | Data::Identifier { name } => names.push(*name),
                Data::MethodInvocation { .. } => {
                    names.extend(self.method_name(base));
                    break;
                }
                _ => break,
            }
            if base != *item {
                break;
            }
        }
        names
    }

    fn dot_expression_up_to_args(&mut self, item: Id, tag: Tag) {
        let base = self.array_base(item);
        match self.data(base) {
            Data::MemberSelect { name, .. } | Data::Identifier { name } => self.token(name),
            Data::MethodInvocation { type_args, .. } => {
                if !type_args.is_empty() {
                    self.builder.open(self.plus(4));
                    self.add_type_arguments(type_args, ZERO);
                    self.builder.push_break(Break {
                        tag: Some(tag),
                        ..Break::new(BreakMode::Unified, "", ZERO)
                    });
                    self.builder.close();
                }
                let name = self.method_name(base).unwrap_or_default();
                self.token(name);
            }
            _ => self.scan(base),
        }
    }

    fn dot_expression_args(&mut self, item: Id, indents: &Indents) {
        if let Data::MethodInvocation { args, .. } = self.data(self.array_base(item)) {
            self.builder.open(indents.type_args);
            self.add_arguments(args, indents.args, indents.hugged);
            self.builder.close();
        }
        self.format_array_indices(&self.array_indices(item));
    }

    fn format_array_indices(&mut self, indices: &[Id]) {
        if indices.is_empty() {
            return;
        }
        self.builder.open(ZERO);
        for index in indices {
            self.token("[");
            self.builder.break_to_fill("");
            self.scan(*index);
            self.token("]");
        }
        self.builder.close();
    }
}
